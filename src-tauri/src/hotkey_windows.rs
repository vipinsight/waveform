//! The Windows hotkey helper: what `src/native/HotkeyHelper.swift` does on a Mac.
//!
//! It runs as the app's own executable started with [`HELPER_FLAG`], so the
//! installer ships one binary and `hotkey.rs` talks to it unchanged: the same
//! newline-delimited JSON over stdin and stdout, and the same key codes. The
//! app asks to watch a macOS virtual key code; this maps it to the Windows
//! virtual key and reports back in the macOS code, so nothing upstream has to
//! know which platform it is on.
//!
//! A low-level keyboard hook sees the bound modifier while another app is in
//! front. Text goes in with the clipboard and a synthetic Ctrl+V, and the
//! clipboard is put back afterwards, as on the Mac.

use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GlobalFree, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
    HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// The argument that turns the app's executable into the helper.
pub const HELPER_FLAG: &str = "--hotkey-helper";

const CF_UNICODETEXT: u32 = 13;

const VK_CONTROL: u16 = 0x11;
const VK_LSHIFT: u16 = 0xA0;
const VK_RSHIFT: u16 = 0xA1;
const VK_LCONTROL: u16 = 0xA2;
const VK_RCONTROL: u16 = 0xA3;
const VK_LMENU: u16 = 0xA4;
const VK_RMENU: u16 = 0xA5;
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;
const VK_C: u16 = 0x43;
const VK_V: u16 = 0x56;
/// Unassigned. Pressed right after a bound Alt goes down, so letting go of Alt
/// is not a lone Alt tap, which would open the focused app's menu bar.
const VK_MASK: u16 = 0xE8;

const SELECTION_COPY_WAIT: Duration = Duration::from_millis(400);
const CLIPBOARD_RESTORE_DELAY: Duration = Duration::from_millis(250);

/// The Windows virtual key being watched; 0 for none.
static WATCHED_VK: AtomicU16 = AtomicU16::new(0);
/// The macOS key code the app asked for, echoed back in every key event.
static WATCHED_CODE: AtomicI64 = AtomicI64::new(0);
static IS_DOWN: AtomicBool = AtomicBool::new(false);
static CHORDED: AtomicBool = AtomicBool::new(false);
static STDOUT: Mutex<()> = Mutex::new(());

/// Maps the macOS key codes in `hotkey::key_code_for` to Windows keys. The
/// Command keys become Ctrl, the nearest key in the same place. Fn has no
/// equivalent: Windows never sees it.
fn virtual_key_for(mac_code: i64) -> Option<u16> {
    Some(match mac_code {
        54 => VK_RCONTROL,
        55 => VK_LCONTROL,
        61 => VK_RMENU,
        58 => VK_LMENU,
        60 => VK_RSHIFT,
        _ => return None,
    })
}

fn emit(event: Value) {
    let _guard = STDOUT.lock();
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{event}");
    let _ = out.flush();
}

/// Runs the helper until the app closes its end of the pipe.
pub fn run() -> ! {
    std::thread::spawn(hook_thread);

    emit(json!({ "type": "ready" }));
    emit_permissions();

    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        handle_command(line.trim());
    }
    std::process::exit(0)
}

fn emit_permissions() {
    // Windows asks for none of these: a hook and SendInput need no grant, and
    // the microphone prompt belongs to the OS privacy settings, which cpal
    // reports by failing to open the device.
    emit(json!({
        "type": "permissions",
        "accessibility": true,
        "inputMonitoring": true,
        "microphone": "granted",
    }));
}

fn handle_command(line: &str) {
    let Ok(payload) = serde_json::from_str::<Value>(line) else {
        return;
    };
    match payload["type"].as_str() {
        Some("watch") => {
            let code = payload["keyCode"].as_i64().unwrap_or(0);
            match virtual_key_for(code) {
                Some(vk) => {
                    WATCHED_CODE.store(code, Ordering::SeqCst);
                    WATCHED_VK.store(vk, Ordering::SeqCst);
                    IS_DOWN.store(false, Ordering::SeqCst);
                    emit(json!({ "type": "tap", "active": true, "listening": true }));
                }
                None => {
                    WATCHED_VK.store(0, Ordering::SeqCst);
                    emit(json!({ "type": "tap", "active": false, "reason": "unsupported-key" }));
                }
            }
        }
        Some("unwatch") => {
            WATCHED_VK.store(0, Ordering::SeqCst);
            IS_DOWN.store(false, Ordering::SeqCst);
            CHORDED.store(false, Ordering::SeqCst);
        }
        Some("paste") => {
            if let Some(text) = payload["text"].as_str().filter(|text| !text.is_empty()) {
                paste(text);
            }
        }
        Some("read-selection") => read_selection(),
        Some("permissions") | Some("request") => emit_permissions(),
        _ => {}
    }
}

// MARK: keyboard hook

fn hook_thread() {
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0);
        if hook.is_null() {
            emit(json!({ "type": "tap", "active": false, "reason": "hook" }));
            return;
        }
        // A low-level hook is called on the thread that installed it, through
        // its message loop.
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(lparam as *const KBDLLHOOKSTRUCT);
        // Our own Ctrl+V and mask key are not the user's typing.
        if info.flags & LLKHF_INJECTED == 0 {
            on_key(info.vkCode as u16, wparam as u32);
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

fn on_key(vk: u16, message: u32) {
    let watched = WATCHED_VK.load(Ordering::SeqCst);
    if watched == 0 {
        return;
    }
    let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
    let up = message == WM_KEYUP || message == WM_SYSKEYUP;
    let code = WATCHED_CODE.load(Ordering::SeqCst);

    if vk == watched {
        if down && !IS_DOWN.swap(true, Ordering::SeqCst) {
            CHORDED.store(false, Ordering::SeqCst);
            if watched == VK_LMENU || watched == VK_RMENU {
                send_keys(&[(VK_MASK, false), (VK_MASK, true)]);
            }
            emit(json!({ "type": "key", "phase": "down", "keyCode": code }));
        } else if up && IS_DOWN.swap(false, Ordering::SeqCst) {
            CHORDED.store(false, Ordering::SeqCst);
            emit(json!({ "type": "key", "phase": "up", "keyCode": code }));
        }
        return;
    }

    // AltGr sends a fake Left Ctrl with Right Alt; that is not a chord.
    if vk == VK_LCONTROL && watched == VK_RMENU {
        return;
    }
    // Only the fact of a chord leaves the hook, never which key it was.
    if down && IS_DOWN.load(Ordering::SeqCst) && !CHORDED.swap(true, Ordering::SeqCst) {
        emit(json!({ "type": "key", "phase": "chord", "keyCode": code }));
    }
}

// MARK: synthetic input

fn send_keys(keys: &[(u16, bool)]) {
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&(vk, release)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if release { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        })
        .collect();
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

fn is_held(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

/// Presses Ctrl with `key`, first letting go of any modifier still held so the
/// app sees Ctrl+V and not Ctrl+Alt+V.
fn press_control(key: u16) {
    let mut keys: Vec<(u16, bool)> = Vec::new();
    for held in [VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN] {
        if is_held(held) {
            if held == VK_LMENU || held == VK_RMENU {
                keys.push((VK_MASK, false));
                keys.push((VK_MASK, true));
            }
            keys.push((held, true));
        }
    }
    keys.extend([(VK_CONTROL, false), (key, false), (key, true), (VK_CONTROL, true)]);
    send_keys(&keys);
}

fn paste(text: &str) {
    let restored = clipboard_text();
    if !set_clipboard_text(text) {
        emit(json!({ "type": "paste", "ok": false, "reason": "clipboard" }));
        return;
    }
    press_control(VK_V);
    emit(json!({ "type": "paste", "ok": true }));

    std::thread::spawn(move || {
        std::thread::sleep(CLIPBOARD_RESTORE_DELAY);
        if let Some(previous) = restored {
            set_clipboard_text(&previous);
        }
    });
}

/// Copies the selection with Ctrl+C and hands it back. Unlike the Mac helper
/// it never presses Ctrl+A when nothing is selected: Windows has no reliable
/// way to tell a text field from a file list, and selecting every file there
/// is the opposite of helpful.
fn read_selection() {
    let restored = clipboard_text();
    let before = unsafe { GetClipboardSequenceNumber() };
    press_control(VK_C);

    let started = Instant::now();
    let mut copied = None;
    while started.elapsed() < SELECTION_COPY_WAIT {
        std::thread::sleep(Duration::from_millis(20));
        if unsafe { GetClipboardSequenceNumber() } != before {
            // The app may still be writing; give it a moment.
            std::thread::sleep(Duration::from_millis(20));
            copied = clipboard_text();
            break;
        }
    }

    if let Some(previous) = restored {
        set_clipboard_text(&previous);
    }
    match copied.filter(|text| !text.trim().is_empty()) {
        Some(text) => emit(json!({ "type": "selection", "ok": true, "text": text })),
        None => emit(json!({ "type": "selection", "ok": false, "reason": "empty" })),
    }
}

// MARK: clipboard

/// Opens the clipboard, retrying briefly: another app may hold it.
fn open_clipboard() -> bool {
    for _ in 0..10 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn clipboard_text() -> Option<String> {
    if !open_clipboard() {
        return None;
    }
    let text = unsafe {
        let handle = GetClipboardData(CF_UNICODETEXT);
        if handle.is_null() {
            None
        } else {
            let pointer = GlobalLock(handle) as *const u16;
            if pointer.is_null() {
                None
            } else {
                let mut length = 0;
                while *pointer.add(length) != 0 {
                    length += 1;
                }
                let text = String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length));
                GlobalUnlock(handle);
                Some(text)
            }
        }
    };
    unsafe { CloseClipboard() };
    text
}

fn set_clipboard_text(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    if !open_clipboard() {
        return false;
    }
    let ok = unsafe {
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
        if memory.is_null() {
            false
        } else {
            let pointer = GlobalLock(memory) as *mut u16;
            if pointer.is_null() {
                GlobalFree(memory);
                false
            } else {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), pointer, wide.len());
                GlobalUnlock(memory);
                // The clipboard owns the memory once this succeeds.
                if SetClipboardData(CF_UNICODETEXT, memory).is_null() {
                    GlobalFree(memory);
                    false
                } else {
                    true
                }
            }
        }
    };
    unsafe { CloseClipboard() };
    ok
}
