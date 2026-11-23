//! AppKit's Dock/menu termination bypasses window-close callbacks. Intercept at
//! applicationShouldTerminate (before GPUI's non-cancellable 200ms will-quit hook).
//! Do not replace GPUI's delegate or swizzle any existing implementation.
use crate::runtime_bridge::CloseSignal;
use std::{
    cell::RefCell,
    ffi::{c_char, c_void},
    sync::atomic::Ordering,
};
thread_local! {
    static CLOSE: RefCell<Option<CloseSignal>> = const { RefCell::new(None) };
    static TERMINATION: RefCell<Termination> = RefCell::new(Termination::default());
}

#[derive(Default)]
struct Termination {
    pending_native: bool,
    completion_handled: bool,
}
#[derive(Debug, PartialEq, Eq)]
enum Completion {
    ReplyNative,
    Quit,
    None,
}
impl Termination {
    fn requested(&mut self, cleanup_complete: bool) -> (usize, bool) {
        if self.pending_native {
            return (2, false);
        } // NSTerminateLater: same pending transaction
        if cleanup_complete || self.completion_handled {
            self.completion_handled = true;
            return (1, false); // NSTerminateNow: no cleanup remains
        }
        self.pending_native = true;
        (2, true) // Defer, never cancel a logout/shutdown transaction.
    }
    fn completed(&mut self) -> Completion {
        if self.completion_handled {
            return Completion::None;
        }
        self.completion_handled = true;
        if std::mem::take(&mut self.pending_native) {
            Completion::ReplyNative
        } else {
            Completion::Quit
        }
    }
}
fn dispatch_completion(action: Completion, reply: impl FnOnce(), quit: impl FnOnce()) {
    match action {
        Completion::ReplyNative => reply(),
        Completion::Quit => quit(),
        Completion::None => {}
    }
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn object_getClass(object: *mut c_void) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
    fn pthread_main_np() -> i32;
    fn class_getInstanceMethod(class: *mut c_void, selector: *mut c_void) -> *mut c_void;
    fn class_addMethod(
        class: *mut c_void,
        selector: *mut c_void,
        implementation: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void, *mut c_void) -> usize,
        types: *const c_char,
    ) -> bool;
}
pub fn set_close_signal(signal: CloseSignal) {
    CLOSE.with(|close| *close.borrow_mut() = Some(signal));
    TERMINATION.with(|state| *state.borrow_mut() = Termination::default());
}

unsafe extern "C-unwind" fn should_terminate(
    _: *mut c_void,
    _: *mut c_void,
    _: *mut c_void,
) -> usize {
    CLOSE.with(|close| {
        let close = close.borrow();
        let completed = close
            .as_ref()
            .is_none_or(|close| close.completed.load(Ordering::Acquire));
        let (reply, start_cleanup) =
            TERMINATION.with(|state| state.borrow_mut().requested(completed));
        if start_cleanup {
            if let Some(close) = close.as_ref() {
                close.request();
            }
            eprintln!("weather-gpui: native termination deferred; NSTerminateLater");
        }
        reply
    })
}

// Called exclusively inside GPUI's App/UI update after core shutdown completes.
// AppKit requires replying to the original Later transaction, not a fresh quit.
pub fn cleanup_finished(cx: &mut gpui_kit::App) {
    assert_eq!(
        unsafe { pthread_main_np() },
        1,
        "native termination reply must run on AppKit main thread"
    );
    let action = TERMINATION.with(|state| state.borrow_mut().completed());
    // Release TLS borrows before calling AppKit: reply may synchronously terminate.
    dispatch_completion(
        action,
        || {
            eprintln!("weather-gpui: native termination reply=YES; main_thread=true");
            // SAFETY: Main thread; NSApplication's documented BOOL reply method.
            unsafe {
                let object_send: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as *const ());
                let reply_send: unsafe extern "C" fn(*mut c_void, *mut c_void, bool) =
                    std::mem::transmute(objc_msgSend as *const ());
                let app = object_send(
                    objc_getClass(c"NSApplication".as_ptr()),
                    sel_registerName(c"sharedApplication".as_ptr()),
                );
                reply_send(
                    app,
                    sel_registerName(c"replyToApplicationShouldTerminate:".as_ptr()),
                    true,
                );
            }
        },
        || {
            eprintln!("weather-gpui: active cleanup complete; quit");
            cx.quit();
        },
    );
}

pub fn install() -> anyhow::Result<()> {
    // SAFETY: Called once on AppKit's main thread, after GPUI installs its delegate.
    // Objective-C selectors below all return object pointers; the installed method
    // follows NSApplicationDelegate's NSUInteger (64-bit) termination ABI.
    unsafe {
        let send: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let app = send(
            objc_getClass(c"NSApplication".as_ptr()),
            sel_registerName(c"sharedApplication".as_ptr()),
        );
        let delegate = send(app, sel_registerName(c"delegate".as_ptr()));
        anyhow::ensure!(!delegate.is_null(), "GPUI AppKit delegate is absent");
        let class = object_getClass(delegate);
        let selector = sel_registerName(c"applicationShouldTerminate:".as_ptr());
        anyhow::ensure!(
            class_getInstanceMethod(class, selector).is_null(),
            "native quit gate already exists; refusing to overwrite it"
        );
        anyhow::ensure!(
            class_addMethod(class, selector, should_terminate, c"Q@:@".as_ptr()),
            "could not install native quit gate"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[test]
    fn native_termination_defers_then_replies_once_and_active_close_quits() {
        let (signal, mut receiver) = CloseSignal::channel();
        let completed = signal.completed.clone();
        set_close_signal(signal);
        let callback = || unsafe {
            should_terminate(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(callback(), 2); // First native request defers the original transaction.
        assert!(*receiver.borrow_and_update());
        assert_eq!(callback(), 2); // Repeated request must not start cleanup again.
        assert!(!receiver.has_changed().unwrap());
        completed.store(true, Ordering::Release);
        assert_eq!(callback(), 2); // Completion raced with the UI notification: still pending.
        let replies = Cell::new(0);
        let quits = Cell::new(0);
        let deliver = |action| {
            dispatch_completion(
                action,
                || replies.set(replies.get() + 1),
                || quits.set(quits.get() + 1),
            )
        };
        for _ in 0..2 {
            deliver(TERMINATION.with(|state| state.borrow_mut().completed()));
        }
        assert_eq!((replies.get(), quits.get()), (1, 0));
        assert_eq!(callback(), 1); // No new cleanup/reply after completion.
        deliver(TERMINATION.with(|state| state.borrow_mut().completed()));
        assert_eq!((replies.get(), quits.get()), (1, 0));
        let mut active = Termination::default();
        deliver(active.completed()); // Button/window/menu close has no native request.
        deliver(active.completed());
        assert_eq!((replies.get(), quits.get()), (1, 1));
        assert_eq!(active.requested(true), (1, false));
        deliver(active.completed());
        assert_eq!((replies.get(), quits.get()), (1, 1));
        let mut already_clean = Termination::default();
        assert_eq!(already_clean.requested(true), (1, false));
        assert_eq!(already_clean.completed(), Completion::None);
        CLOSE.with(|close| close.borrow_mut().take());
    }
}
