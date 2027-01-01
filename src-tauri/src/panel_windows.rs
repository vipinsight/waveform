//! Windows half of `panel.rs`: a HUD that never takes focus.
//!
//! The paste is a synthetic Ctrl+V and lands wherever focus is, so clicking
//! the HUD must not bring Waveform forward. `WS_EX_NOACTIVATE` is the Windows
//! answer to the non-activating panel; `WS_EX_TOOLWINDOW` keeps the window out
//! of Alt+Tab.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

fn handle(window: &tauri::WebviewWindow) -> Result<HWND, String> {
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    let pointer = hwnd.0 as HWND;
    if pointer.is_null() {
        return Err("the window has no HWND".into());
    }
    Ok(pointer)
}

pub fn make_non_activating(window: &tauri::WebviewWindow) -> Result<(), String> {
    let hwnd = handle(window)?;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let style = style | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST) as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
    }
    keep_above_full_screen(window)
}

/// Keeps the window above others without activating it.
pub fn keep_above_full_screen(window: &tauri::WebviewWindow) -> Result<(), String> {
    let hwnd = handle(window)?;
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
    if ok == 0 {
        return Err("SetWindowPos refused".into());
    }
    Ok(())
}
