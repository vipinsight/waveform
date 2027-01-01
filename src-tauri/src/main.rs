#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The installed app is also its own hotkey helper; see hotkey_windows.rs.
    #[cfg(windows)]
    if std::env::args().any(|arg| arg == waveform_lib::hotkey_windows::HELPER_FLAG) {
        waveform_lib::hotkey_windows::run();
    }
    waveform_lib::run()
}
