//! Windows half of `focus.rs`: keeps dictated text going to the app it was
//! spoken into.
//!
//! The interface matches the macOS module, which speaks in process ids. A
//! process can own many windows, so the window last seen in front is kept
//! beside its pid, and `activate` brings back that window.

use std::sync::Mutex;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow, SetForegroundWindow,
    ShowWindow, SW_RESTORE,
};

/// The last foreground window seen, by its owner's pid. Stored as an address:
/// a raw HWND is not `Send`.
static LAST_SEEN: Mutex<Option<(i32, usize)>> = Mutex::new(None);

fn own_pid() -> i32 {
    std::process::id() as i32
}

/// Process id of the app whose window is in front.
pub fn frontmost_pid() -> Option<i32> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if pid == 0 {
            return None;
        }
        let pid = pid as i32;
        if pid != own_pid() {
            if let Ok(mut last) = LAST_SEEN.lock() {
                *last = Some((pid, window as usize));
            }
        }
        Some(pid)
    }
}

/// The frontmost app, unless it is Waveform itself.
pub fn frontmost_other_app() -> Option<i32> {
    frontmost_pid().filter(|pid| *pid != own_pid())
}

pub fn waveform_is_frontmost() -> bool {
    frontmost_pid() == Some(own_pid())
}

/// Brings `pid`'s window forward. False when it has closed or Windows refused.
pub fn activate(pid: i32) -> bool {
    let Some(address) = LAST_SEEN
        .lock()
        .ok()
        .and_then(|last| *last)
        .filter(|(seen, _)| *seen == pid)
        .map(|(_, address)| address)
    else {
        return false;
    };
    let window = address as HWND;
    unsafe {
        if IsWindow(window) == 0 {
            return false;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window) != 0
    }
}
