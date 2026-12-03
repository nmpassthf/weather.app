//! Unified cross-platform host integration across Ubuntu 22 (Linux), macOS 14+, and Windows 10+:
//! - Reduced-motion accessibility preference detection (`reduced_motion`)
//! - Platform-appropriate keyboard shortcut labels (`⌘K` vs `Ctrl+K`) and titlebar geometry
//! - Daemon service installation capability metadata (`SERVICE_INSTALL_SUPPORTED`)
//! - Graceful window/process termination handshake (`install_quit_gate`, `set_close_signal`, `finish_quit`)
use crate::runtime_bridge::CloseSignal;
use gpui_kit::App;

/// Whether the current desktop OS has a native daemon service backend (`systemd` on Linux,
/// Windows SCM on Windows 10+; macOS uses on-demand supervisor startup).
pub(crate) const SERVICE_INSTALL_SUPPORTED: bool = cfg!(any(target_os = "linux", windows));

pub(crate) fn service_install_caption() -> &'static str {
    if cfg!(target_os = "linux") {
        "注册并启用 systemd 用户级后台服务（~/.config/systemd/user）"
    } else if cfg!(windows) {
        "注册并启动 Windows 系统服务（需以管理员身份运行）"
    } else {
        "macOS 采用应用按需拉起守护进程模式，无需安装系统服务"
    }
}

/// Formats keyboard shortcut hints cleanly per OS (`⌘R` on macOS, `Ctrl+R` on Ubuntu/Windows).
pub(crate) fn shortcut_hint(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

/// Left padding inside the custom `TitleBar` to clear native window controls where applicable.
pub(crate) fn titlebar_left_inset(fullscreen: bool) -> f32 {
    if cfg!(target_os = "macos") && !fullscreen {
        80.
    } else {
        16.
    }
}

/// Top padding inside fullscreen overlays so HUD bars clear native traffic lights on macOS.
pub(crate) fn overlay_top_inset(fullscreen: bool) -> f32 {
    if cfg!(target_os = "macos") && !fullscreen {
        16.
    } else {
        0.
    }
}

/// Queries the host OS accessibility reduced-motion preference on Ubuntu 22, macOS, and Windows 10.
pub(crate) fn reduced_motion() -> bool {
    if std::env::var_os("WEATHER_REDUCE_MOTION")
        .is_some_and(|v| matches!(v.to_str(), Some("1" | "true" | "TRUE")))
    {
        return true;
    }
    os_impl::reduced_motion()
}

pub(crate) fn install_quit_gate() -> anyhow::Result<()> {
    os_impl::install_quit_gate()
}

pub(crate) fn set_close_signal(signal: CloseSignal) {
    os_impl::set_close_signal(signal);
}

pub(crate) fn finish_quit(cx: &mut App) {
    os_impl::finish_quit(cx);
}

#[cfg(target_os = "macos")]
mod os_impl {
    use crate::runtime_bridge::CloseSignal;
    use gpui_kit::App;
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
    pub(super) struct Termination {
        pending_native: bool,
        completion_handled: bool,
    }

    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Completion {
        ReplyNative,
        Quit,
        None,
    }

    impl Termination {
        pub(super) fn requested(&mut self, cleanup_complete: bool) -> (usize, bool) {
            if self.pending_native {
                return (2, false);
            }
            if cleanup_complete || self.completion_handled {
                self.completion_handled = true;
                return (1, false);
            }
            self.pending_native = true;
            (2, true)
        }

        pub(super) fn completed(&mut self) -> Completion {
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

    pub(super) fn dispatch_completion(
        action: Completion,
        reply: impl FnOnce(),
        quit: impl FnOnce(),
    ) {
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
            implementation: unsafe extern "C-unwind" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
            ) -> usize,
            types: *const c_char,
        ) -> bool;
    }

    pub(super) fn reduced_motion() -> bool {
        // SAFETY: called only on GPUI's main thread; NSWorkspace and both selectors are public AppKit APIs.
        unsafe {
            assert_ne!(pthread_main_np(), 0);
            let object_send: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let bool_send: unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool =
                std::mem::transmute(objc_msgSend as *const ());
            let workspace = object_send(
                objc_getClass(c"NSWorkspace".as_ptr()),
                sel_registerName(c"sharedWorkspace".as_ptr()),
            );
            bool_send(
                workspace,
                sel_registerName(c"accessibilityDisplayShouldReduceMotion".as_ptr()),
            )
        }
    }

    pub(super) fn set_close_signal(signal: CloseSignal) {
        CLOSE.with(|close| *close.borrow_mut() = Some(signal));
        TERMINATION.with(|state| *state.borrow_mut() = Termination::default());
    }

    pub(super) unsafe extern "C-unwind" fn should_terminate(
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

    pub(super) fn finish_quit(cx: &mut App) {
        assert_eq!(
            unsafe { pthread_main_np() },
            1,
            "native termination reply must run on AppKit main thread"
        );
        let action = TERMINATION.with(|state| state.borrow_mut().completed());
        dispatch_completion(
            action,
            || {
                eprintln!("weather-gpui: native termination reply=YES; main_thread=true");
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

    pub(super) fn install_quit_gate() -> anyhow::Result<()> {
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
            assert_eq!(callback(), 2);
            assert!(*receiver.borrow_and_update());
            assert_eq!(callback(), 2);
            assert!(!receiver.has_changed().unwrap());
            completed.store(true, Ordering::Release);
            assert_eq!(callback(), 2);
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
            assert_eq!(callback(), 1);
            deliver(TERMINATION.with(|state| state.borrow_mut().completed()));
            assert_eq!((replies.get(), quits.get()), (1, 0));
            let mut active = Termination::default();
            deliver(active.completed());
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
}

#[cfg(windows)]
mod os_impl {
    use crate::runtime_bridge::CloseSignal;
    use gpui_kit::App;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };

    pub(super) fn reduced_motion() -> bool {
        let mut animations_enabled: i32 = 1;
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes a Win32 BOOL (i32) to `pvParam`.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut animations_enabled as *mut i32).cast(),
                0,
            )
        };
        ok != 0 && animations_enabled == 0
    }

    pub(super) fn install_quit_gate() -> anyhow::Result<()> {
        Ok(())
    }

    pub(super) fn set_close_signal(_signal: CloseSignal) {}

    pub(super) fn finish_quit(cx: &mut App) {
        cx.quit();
    }
}

#[cfg(all(not(target_os = "macos"), not(windows)))]
mod os_impl {
    use crate::runtime_bridge::CloseSignal;
    use gpui_kit::App;
    use std::sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Duration;

    static REDUCED: AtomicBool = AtomicBool::new(false);
    static WATCHER: OnceLock<()> = OnceLock::new();

    /// Non-blocking Ubuntu 22 / GNOME / FreeDesktop accessibility animation check.
    /// Polls `gsettings` off the UI thread with zero extra shared-library dependencies
    /// so the binary keeps `GLIBC <= 2.35` portability.
    pub(super) fn reduced_motion() -> bool {
        WATCHER.get_or_init(|| {
            let _ = std::thread::Builder::new()
                .name("weather-linux-motion".into())
                .spawn(|| {
                    loop {
                        if let Ok(out) = std::process::Command::new("gsettings")
                            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
                            .stdin(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .output()
                            && out.status.success()
                        {
                            let val = String::from_utf8_lossy(&out.stdout);
                            REDUCED.store(val.trim() == "false", Ordering::Relaxed);
                        }
                        std::thread::sleep(Duration::from_secs(5));
                    }
                });
        });
        REDUCED.load(Ordering::Relaxed)
    }

    pub(super) fn install_quit_gate() -> anyhow::Result<()> {
        Ok(())
    }

    pub(super) fn set_close_signal(_signal: CloseSignal) {}

    pub(super) fn finish_quit(cx: &mut App) {
        cx.quit();
    }
}
