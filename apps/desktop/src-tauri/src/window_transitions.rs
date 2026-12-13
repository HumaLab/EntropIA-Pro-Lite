//! Windows: no DWM animation when the main window maximizes or restores.
//!
//! The main window is frameless (`decorations: false`). While DWM runs its
//! maximize/restore animation, a frameless Tauri window on Windows is not
//! drawn for one to several frames, so the windows behind it show through.
//! Turning the animation off for this window makes the change instantaneous
//! and the window stays on screen (measured on a minimal Tauri 2.13 app: the
//! window was missing in 8 of 8 transitions with the animation, in 0 of 8
//! without it). The only visible cost is the zoom effect itself.

/// Best effort: a failure only leaves the default animation in place.
#[cfg(windows)]
pub fn disable_dwm_transitions(window: &tauri::WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};

    let hwnd = match window.hwnd() {
        Ok(hwnd) => hwnd,
        Err(error) => {
            log::warn!(target: "window", "window transitions left on: no window handle: {error}");
            return;
        }
    };
    // DWMWA_TRANSITIONS_FORCEDISABLED takes a Win32 BOOL (4-byte integer).
    let disabled: i32 = 1;
    // SAFETY: `hwnd` is the live main window and the pointer/size describe
    // `disabled`, which outlives the call.
    let result = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            std::ptr::from_ref(&disabled).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    if let Err(error) = result {
        log::warn!(target: "window", "window transitions left on: {error}");
    }
}
