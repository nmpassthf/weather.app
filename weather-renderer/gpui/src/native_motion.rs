//! Read AppKit's existing accessibility preference on the UI thread. No new setting.
use std::ffi::{c_char, c_void};
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
    fn pthread_main_np() -> i32;
}
pub(crate) fn reduced() -> bool {
    // SAFETY: called only by GPUI main-thread updates; NSWorkspace and both
    // selectors are public AppKit APIs with the exact object/BOOL signatures.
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
