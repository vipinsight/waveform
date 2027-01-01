//! Tauri host for Waveform.
//!
//! The window layer -- UI, audio capture, segmentation, the overlay meter -- is
//! shared with the Electron build and reached through the same `window.waveform`
//! surface. This crate supplies that surface natively.

mod audio;
mod download;
#[cfg_attr(windows, path = "focus_windows.rs")]
mod focus;
mod gestures;
mod hinglish;
mod history;
mod install;
mod logs;
mod hotkey;
#[cfg(windows)]
pub mod hotkey_windows;
pub mod diarize;
pub mod diarize_eval;
mod dev_reset;
mod dictation;
mod dictionary;
mod echo;
mod local_llm;
mod meeting;
mod meetings;
mod mic;
mod model_server;
#[cfg_attr(windows, path = "panel_windows.rs")]
mod panel;
mod paths;
mod resources;
mod retention;
mod rewrite;
mod settings;
mod stats;
mod store;
mod summary;
#[doc(hidden)]
pub mod tinyasr;
mod transcribe;
mod updates;
#[doc(hidden)]
pub mod whisper_cpp;

use dictation::{Dictation, DictationPhrase, DictationStatus, HotkeyStatus, Notice};
use dictionary::{DictionaryStore, Suggestion, Term};
use meeting::{MeetingDetail, Recorder, RecorderStatus};
use meetings::{Meeting, MeetingsStore};
use transcribe::Engine;
use history::{Dictation as SavedDictation, HistoryStore, NewDictation};
use local_llm::{LocalDownloads, LocalModelStatus};
use model_server::{ModelEvent, ModelServer, ModelStatus, MODELS};
use rewrite::{AiStatus, Rewriter};
use serde::{Deserialize, Serialize};
use settings::{AppSettings, SettingsStore};
use stats::{AppStats, StatsStore};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use tauri::menu::{AboutMetadata, CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{
    Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as AutostartManagerExt};
use tokio::sync::Mutex;

const MAIN_LABEL: &str = "main";
const OVERLAY_LABEL: &str = "overlay";
const MEETING_PANEL_LABEL: &str = "meeting-panel";
const MEETING_PILL_LABEL: &str = "meeting-pill";
/// The meeting pill's window, which is the pill itself plus a two-point rim,
/// matching `meeting-pill.css`. No margin beyond that: a transparent window
/// still swallows clicks meant for whatever is underneath.
const MEETING_PILL_WIDTH: f64 = 112.0;
const MEETING_PILL_HEIGHT: f64 = 36.0;
/// How far below the menu bar the pill first appears.
const MEETING_PILL_TOP_MARGIN: f64 = 10.0;
/// The panel never gets narrower than this, so a small display still fits a
/// line of transcript beside its time and speaker.
const MEETING_PANEL_MIN_WIDTH: u32 = 320;
const AUTOSTART_ARG: &str = "--autostart";
/// Large enough for the pill and the tooltips it raises above itself. The
/// window is transparent but not click-through, so it is kept only as big as
/// the widest tooltip actually needs.
const OVERLAY_WIDTH: f64 = 208.0;
const OVERLAY_HEIGHT: f64 = 66.0;
/// Where the pill sits inside that window, matching `overlay.css`. The tooltips
/// live above it, so the space is not shared evenly and the pill cannot simply
/// be centred -- centring would mean matching the tooltip band with dead
/// transparent window below, which swallows clicks meant for other apps.
///
/// The pill is anchored by its bottom edge so that unfolding raises its top and
/// leaves the bottom still. These have to agree with the stylesheet.
const OVERLAY_PILL_CX: f64 = 104.0;
const OVERLAY_PILL_BOTTOM: f64 = 2.0;
/// The resting bar's height, also from `overlay.css`.
const OVERLAY_REST_HEIGHT: f64 = 6.0;
/// A saved position refers to the resting bar's centre: that mark is what the
/// user sees and drags, whatever the capsule does when it opens.
const OVERLAY_PILL_CY: f64 =
    OVERLAY_HEIGHT - OVERLAY_PILL_BOTTOM - OVERLAY_REST_HEIGHT / 2.0;
/// A deliberate one-off drop, asked for once the capsule began opening upward:
/// the resting mark can sit nearer the screen edge when nothing grows below it.
///
/// It applies only while no centre has been recorded, which is what makes it
/// happen once. Reading it back gives the same answer every launch, and the
/// moment the HUD is dragged the new position is saved with a centre beside it
/// and the nudge stops applying -- so it can never accumulate.
const OVERLAY_PILL_NUDGE: f64 = 6.0;
/// Where the pill's centre sat before it had tooltips to make room for. A
/// position saved back then still refers to that layout, so it is corrected
/// when read rather than rewritten -- which keeps the correction idempotent
/// however many times the app starts.
const LEGACY_PILL_CX: f64 = 61.0;
const LEGACY_PILL_CY: f64 = 24.0;
const EDGE_MARGIN: f64 = 88.0;

pub struct AppState {
    settings: Arc<Mutex<SettingsStore>>,
    logs: Arc<logs::Logs>,
    stats: Arc<Mutex<StatsStore>>,
    history: Arc<Mutex<HistoryStore>>,
    dictionary: Arc<Mutex<DictionaryStore>>,
    engine: Engine,
    recorder: Arc<Recorder>,
    models: Arc<ModelServer>,
    dictation: Arc<Dictation>,
    rewriter: Arc<Rewriter>,
    /// Fetches the models the local polish engine runs.
    polish_downloads: Arc<LocalDownloads>,
    /// Bounds captured when an overlay drag begins, so moves are relative.
    drag_origin: Mutex<Option<(f64, f64)>>,
    /// Set once a quit has stopped the meeting, so the second exit goes through.
    quitting_after_stop: AtomicBool,
    /// Mirrors the setting of the same name.
    ///
    /// Window events arrive on the main thread, where blocking on the async
    /// settings lock could deadlock against a task already holding it. Closing
    /// a window is the worst possible place to risk that, so this one flag is
    /// kept where it can be read without waiting.
    hide_dock_when_closed: AtomicBool,
    /// True once the main window's page is loaded and listening; false while
    /// it loads and while there is no window.
    main_window_ready: AtomicBool,
    /// A page the window was asked to open while it was still loading.
    main_window_pending: StdMutex<Option<(&'static str, serde_json::Value)>>,
    /// Where the main window was, and how big, when it was last closed, so a
    /// rebuilt window comes back in the same place. Forgotten on quit.
    main_window_frame: StdMutex<Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)>>,
    /// WebKit enumerates input devices; the tray uses this cached list when
    /// Waveform's main window is closed.
    microphones: StdMutex<Vec<MicrophoneDevice>>,
    /// When the pointer was last over the HUD, in Unix milliseconds, from
    /// `watch_overlay_hover`. Read on the main thread while handling reopen,
    /// so it cannot be a lock.
    overlay_hovered_at: AtomicU64,
    /// The part of the HUD's window that is actually the pill, reported by the
    /// HUD itself because the shape is decided in CSS. Everything outside it is
    /// made click-through.
    overlay_hit_region: StdMutex<Option<(f64, f64, f64, f64)>>,
    capture: Arc<mic::NativeCapture>,
}

#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct MicrophoneDevice {
    id: String,
    label: String,
    display_label: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MicrophoneResult {
    granted: bool,
    status: String,
}

/// The window chrome (traffic lights, title bar) follows the app's native
/// appearance, not the page's CSS. Pin it to the app's theme so the buttons
/// stay legible when the app and macOS disagree; "system" follows macOS.
fn apply_theme(app: &tauri::AppHandle, theme: &str) {
    app.set_theme(match theme {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    });
}

/// Shows or hides the Dock icon. Windows has no Dock: the taskbar button comes
/// and goes with the window itself, so there is nothing to do there.
fn set_dock_icon(app: &tauri::AppHandle, visible: bool) {
    #[cfg(target_os = "macos")]
    {
        let policy = if visible {
            tauri::ActivationPolicy::Regular
        } else {
            tauri::ActivationPolicy::Accessory
        };
        let _ = app.set_activation_policy(policy);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, visible);
}

/// Brings the window back and restores the Dock icon with it.
///
/// The Dock icon and the window are shown together: an app in the Dock whose
/// icon does nothing when clicked is worse than one that is not there at all.
///
/// The window is built here, on demand, and destroyed when it is closed: its
/// web process is the largest part of Waveform's memory, and nothing but the
/// window's own page needs it. Dictation lives in the HUD and meetings in
/// Rust, so both carry on with no window at all.
fn present_main_window(app: &tauri::AppHandle) {
    set_dock_icon(app, true);
    let window = match app.get_webview_window(MAIN_LABEL) {
        Some(window) => window,
        None => match build_main_window(app) {
            Ok(window) => window,
            Err(error) => {
                eprintln!("Could not open the Waveform window: {error}");
                return;
            }
        },
    };
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// Brings the window up on a particular page, such as settings.
///
/// A window that was just built has no page listening yet, so the request is
/// kept until the page says it is ready (`main_window_ready`) and sent then.
fn present_main_window_on(app: &tauri::AppHandle, event: &'static str, payload: serde_json::Value) {
    present_main_window(app);
    let state = app.state::<AppState>();
    if state.main_window_ready.load(Ordering::SeqCst) {
        let _ = app.emit_to(MAIN_LABEL, event, payload);
    } else if let Ok(mut pending) = state.main_window_pending.lock() {
        *pending = Some((event, payload));
    }
}

/// Builds the main window from its entry in `tauri.conf.json`, which has
/// `create: false` so that nothing is built until the window is wanted.
fn build_main_window(app: &tauri::AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN_LABEL)
        .cloned()
        .ok_or(tauri::Error::WindowNotFound)?;
    app.state::<AppState>()
        .main_window_ready
        .store(false, Ordering::SeqCst);
    let window = WebviewWindowBuilder::from_config(app, &config)?
        .title(app_display_name())
        .build()?;
    // Before it is shown (the config builds it hidden), so it never jumps.
    let frame = app
        .state::<AppState>()
        .main_window_frame
        .lock()
        .ok()
        .and_then(|frame| *frame);
    if let Some((position, size)) = frame {
        let _ = window.set_size(size);
        let _ = window.set_position(position);
    }

    // Closing destroys the window and its web process; the next
    // `present_main_window` builds a fresh one. The app itself stays: the HUD
    // is a window that is never closed, so this is never the last one.
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { .. } = event {
            let state = handle.state::<AppState>();
            state.main_window_ready.store(false, Ordering::SeqCst);
            if let Some(window) = handle.get_webview_window(MAIN_LABEL) {
                if let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) {
                    if let Ok(mut frame) = state.main_window_frame.lock() {
                        *frame = Some((position, size));
                    }
                }
            }
            if state.hide_dock_when_closed.load(Ordering::Relaxed) {
                set_dock_icon(&handle, false);
            }
        }
    });
    Ok(window)
}

/// The window's page has its listeners up: send it anything that was asked of
/// it while it was loading.
#[tauri::command]
fn main_window_ready(app: tauri::AppHandle, state: State<'_, AppState>) {
    state.main_window_ready.store(true, Ordering::SeqCst);
    let pending = state.main_window_pending.lock().ok().and_then(|mut slot| slot.take());
    if let Some((event, payload)) = pending {
        let _ = app.emit_to(MAIN_LABEL, event, payload);
    }
}

#[tauri::command]
async fn show_main_window(app: tauri::AppHandle) -> Result<(), String> {
    present_main_window(&app);
    Ok(())
}

#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// The name on the Dock, the menu bar and the window. The checkout build is
/// "Waveform Dev" so it is not the copy in /Applications; a release is
/// "Waveform". Read from the bundle rather than compiled in, because the two
/// share this binary and disagree only in the Info.plist `pnpm app` writes.
#[tauri::command]
fn app_name() -> String {
    app_display_name()
}

/// Display name from this bundle's Info.plist, or "Waveform" when there is none
/// — tests, and a binary launched outside an `.app`.
fn app_display_name() -> String {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        bundle_plist_string("CFBundleDisplayName")
            .or_else(|| bundle_plist_string("CFBundleName"))
            .unwrap_or_else(|| "Waveform".into())
    })
    .clone()
}

fn bundle_plist_string(key: &str) -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let plist = exe.parent()?.parent()?.join("Info.plist");
    plist_string(&std::fs::read_to_string(plist).ok()?, key)
}

fn plist_string(body: &str, key: &str) -> Option<String> {
    let marker = format!("<key>{key}</key>");
    let rest = body.split_once(&marker)?.1.trim_start();
    let rest = rest.strip_prefix("<string>")?;
    let (value, _) = rest.split_once("</string>")?;
    Some(value.to_string())
}

/// Opens an address in the system browser. The settings window must not
/// navigate itself, so About's links hand the URL over instead.
#[tauri::command]
fn open_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    if !is_web_url(&url) {
        return Err("Only web addresses can be opened.".into());
    }
    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(|error| error.to_string())
}

fn is_web_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.settings.lock().await.value())
}

/// Device discovery belongs to WebKit because it owns getUserMedia. Keep a
/// short validated copy for the native menu bar, which has no media-device API.
#[tauri::command]
async fn set_available_microphones(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    devices: Vec<MicrophoneDevice>,
) -> Result<(), String> {
    let devices = devices
        .into_iter()
        .filter_map(|device| {
            let id: String = device.id.trim().chars().take(1_024).collect();
            let label: String = device.label.trim().chars().take(200).collect();
            let display_label: String = device.display_label.trim().chars().take(220).collect();
            (!id.is_empty() && !label.is_empty()).then_some(MicrophoneDevice {
                id,
                label,
                display_label,
            })
        })
        .take(32)
        .collect::<Vec<_>>();
    {
        let mut microphones = state.microphones.lock().map_err(|_| "Microphone list unavailable")?;
        if *microphones == devices {
            return Ok(());
        }
        *microphones = devices;
    }

    let settings = state.settings.lock().await.value();
    if settings.menu_bar_icon {
        refresh_tray_menu(&app);
    }
    Ok(())
}

/// Applies a partial patch.
///
/// The interface sends only the fields it changed. Deserializing straight into
/// `AppSettings` would fill every absent field with a default -- and because a
/// default is a *valid* value, normalization would keep it, so changing one
/// setting would quietly reset all the others. The patch is merged onto the
/// current value first.
#[tauri::command]
async fn update_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    patch: serde_json::Value,
) -> Result<AppSettings, String> {
    let (previous, next) = {
        let mut settings = state.settings.lock().await;
        let previous = settings.value();
        let merged = merge_settings(&previous, &patch)?;
        (previous, settings.update(merged))
    };

    if next.model_id != previous.model_id {
        let models = state.models.clone();
        let id = next.model_id.clone();
        tauri::async_runtime::spawn(async move {
            let _ = models.select(&id).await;
        });
        if next.menu_bar_icon {
            refresh_tray_menu(&app);
        }
    }

    if next.hotkey_id != previous.hotkey_id
        || next.hold_ms != previous.hold_ms
        || next.double_tap_ms != previous.double_tap_ms
    {
        state.dictation.apply_settings().await;
    }
    if next.menu_bar_icon != previous.menu_bar_icon {
        set_tray_visibility(&app, next.menu_bar_icon);
    }
    if next.launch_at_login != previous.launch_at_login {
        set_launch_at_login(&app, next.launch_at_login);
    }
    if next.show_flow_bar_always != previous.show_flow_bar_always {
        state.dictation.apply_flow_bar_setting().await;
    }
    if next.meetings_enabled != previous.meetings_enabled && next.menu_bar_icon {
        refresh_tray_menu(&app);
    }
    if next.microphone_device_id != previous.microphone_device_id
        || next.microphone_device_name != previous.microphone_device_name
    {
        if next.menu_bar_icon {
            refresh_tray_menu(&app);
        }
    }
    state
        .hide_dock_when_closed
        .store(next.hide_dock_when_closed, Ordering::Relaxed);
    // Turning the setting off while the Dock icon is already hidden has to put
    // it back, or the change appears not to have applied until a restart.
    if !next.hide_dock_when_closed && previous.hide_dock_when_closed {
        set_dock_icon(&app, true);
    }

    if next.polish_engine != previous.polish_engine
        || next.polish_level != previous.polish_level
        || (next.polish_engine == "local" && next.local_model_id != previous.local_model_id)
    {
        state.rewriter.engine_changed().await;
    }

    if next.hide_from_screen_share != previous.hide_from_screen_share {
        set_meeting_windows_shareable(&app, !next.hide_from_screen_share);
    }

    if next.theme != previous.theme {
        apply_theme(&app, &next.theme);
    }

    if next.polish_shortcut != previous.polish_shortcut {
        state
            .dictation
            .apply_polish_shortcut(&next.polish_shortcut)
            .await;
    }

    let _ = app.emit("settings-changed", &next);
    Ok(next)
}

#[tauri::command]
async fn get_history(state: State<'_, AppState>) -> Result<Vec<SavedDictation>, String> {
    state.history.lock().await.entries()
}

#[tauri::command]
async fn delete_dictation(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<SavedDictation>, String> {
    let entries = state.history.lock().await.remove(&id)?;
    let _ = app.emit("history-changed", &entries);
    Ok(entries)
}

#[tauri::command]
async fn clear_history(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<SavedDictation>, String> {
    let entries = state.history.lock().await.clear()?;
    let _ = app.emit("history-changed", &entries);
    Ok(entries)
}

#[tauri::command]
async fn get_dictation_audio(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<u8>, String> {
    state.history.lock().await.audio(&id)
}

/// Copies a dictation's recording into Downloads and shows it in Finder.
///
/// Downloads rather than a save panel: it needs no extra plugin, and Finder
/// opening on the file is the "where did it go" answer a panel would give.
/// The name comes from the window (it formats the time locally) and is
/// reduced to a bare file name here, so it cannot point anywhere else.
#[tauri::command]
async fn save_dictation_audio(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    file_name: String,
) -> Result<String, String> {
    let bytes = state.history.lock().await.audio(&id)?;
    let dir = app
        .path()
        .download_dir()
        .map_err(|_| "Could not find the Downloads folder.".to_string())?;
    let path = unused_path(&dir, &export_file_stem(&file_name));
    std::fs::write(&path, bytes).map_err(|error| format!("Could not save the audio: {error}"))?;
    let _ = app.opener().reveal_item_in_dir(&path);
    Ok(path.to_string_lossy().into_owned())
}

/// A file name with no directory in it, and no extension (".wav" is added).
fn export_file_stem(requested: &str) -> String {
    let stem: String = requested
        .trim()
        .trim_end_matches(".wav")
        .chars()
        .filter(|character| !matches!(character, '/' | '\\' | ':' | '\0'))
        .take(120)
        .collect();
    let stem = stem.trim().trim_start_matches('.').to_string();
    if stem.is_empty() {
        "Waveform dictation".into()
    } else {
        stem
    }
}

/// `stem.wav`, or `stem 2.wav` and onward when that is taken.
fn unused_path(dir: &std::path::Path, stem: &str) -> std::path::PathBuf {
    let first = dir.join(format!("{stem}.wav"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|index| dir.join(format!("{stem} {index}.wav")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(first)
}

/// Saves a file transcription the same way a spoken one is saved.
#[tauri::command]
async fn save_dictation(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    text: String,
    wav_bytes: Option<Vec<u8>>,
) -> Result<Vec<SavedDictation>, String> {
    let settings = state.settings.lock().await.value();
    let entries = state.history.lock().await.add(NewDictation {
        transcribed: &text,
        polished: None,
        speech_model: &settings.model_id,
        polish_model: None,
        wav: wav_bytes.as_deref().filter(|_| settings.save_audio),
    })?;
    let _ = app.emit("history-changed", &entries);
    Ok(entries)
}

/// Replaces the words on a saved dictation after a re-transcription.
#[tauri::command]
async fn update_dictation(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    text: String,
) -> Result<Vec<SavedDictation>, String> {
    let entries = state.history.lock().await.update_text(&id, &text)?;
    let _ = app.emit("history-changed", &entries);
    Ok(entries)
}

#[tauri::command]
async fn get_stats(state: State<'_, AppState>) -> Result<AppStats, String> {
    Ok(state.stats.lock().await.value())
}

/// The calendar, months and streaks behind the Overview.
#[tauri::command]
async fn get_activity(state: State<'_, AppState>) -> Result<stats::Activity, String> {
    Ok(state.stats.lock().await.activity())
}

#[tauri::command]
async fn get_model_state(state: State<'_, AppState>) -> Result<ModelEvent, String> {
    Ok(state.models.state().await)
}

#[tauri::command]
async fn start_model(state: State<'_, AppState>) -> Result<(), String> {
    state.models.start().await
}

#[tauri::command]
async fn select_model(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), String> {
    // Persist before starting: otherwise the choice is lost on relaunch, and
    // the next settings broadcast snaps the picker back to the stored value.
    let next = {
        let mut settings = state.settings.lock().await;
        let mut value = settings.value();
        value.model_id = model_id.clone();
        settings.update(value)
    };
    let _ = app.emit("settings-changed", &next);
    // The menu bar carries the same tick, so it has to hear about a choice
    // made in the window.
    if next.menu_bar_icon {
        refresh_tray_menu(&app);
    }

    state.models.select(&next.model_id).await
}

/// Fetches a model's weights.
///
/// Slow enough that the interface watches `model-event` for progress rather
/// than this reply, but still awaited: the row cannot say what it is until the
/// download has actually finished one way or the other.
#[tauri::command]
async fn download_model(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), String> {
    let outcome = state.models.download_weights(&model_id).await;
    // A model that has arrived is one the menu bar can now switch to, where a
    // moment ago it was greyed out.
    if outcome.is_ok() && state.settings.lock().await.value().menu_bar_icon {
        refresh_tray_menu(&app);
    }
    outcome
}

/// Deletes a model's weight files from disk.
#[tauri::command]
async fn delete_model(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), String> {
    let outcome = state.models.delete_weights(&model_id).await;
    if outcome.is_ok() && state.settings.lock().await.value().menu_bar_icon {
        refresh_tray_menu(&app);
    }
    outcome
}

/// Stops an in-flight Whisper download.
#[tauri::command]
async fn cancel_model_download(state: State<'_, AppState>) -> Result<(), String> {
    state.models.cancel_download();
    Ok(())
}

/// Asks whether there is a newer version. `None` means this is the newest.
///
/// Always checks, even with the automatic check switched off: the switch is
/// about requests the user did not ask for, and pressing the button is asking.
#[tauri::command]
async fn check_for_update(app: tauri::AppHandle) -> Result<Option<updates::UpdateInfo>, String> {
    updates::check(&app).await
}

/// Installs the downloaded version and relaunches into it.
///
/// The engine is stopped first. It is a separate process of several hundred
/// megabytes that would not notice its parent being replaced, and the same
/// reason the signal handler stops it before exiting.
#[tauri::command]
async fn install_update(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    updates::install(&app).await?;
    state.models.stop().await;
    app.restart();
}

/// Frees the models loaded into this process's own memory, before it exits.
///
/// Required, not just tidy. whisper.cpp and llama.cpp keep their weights in
/// Metal buffers, and ggml's Metal device is a C++ static that `exit` destroys.
/// Destroying it while a buffer is still alive trips an assertion in ggml, so
/// quitting with a model loaded aborted -- which macOS reports as "quit
/// unexpectedly" on the next launch.
///
/// Synchronous, because the Exit event arrives on the main thread and the
/// async runtime cannot be relied on from there: a task waiting on the main
/// thread for a window property never finishes, and has stalled a timed wait
/// on the runtime past its own deadline.
fn release_models(state: &AppState) {
    state.models.drop_in_process_now();
    state.rewriter.unload_local_now();
}

/// Whether Settings should offer "Reset to a new install".
#[tauri::command]
fn is_dev_build() -> bool {
    dev_reset::ENABLED
}

/// Erases this build's data, models, settings and macOS permissions, then
/// relaunches it as a first run. Dev build only; see `dev_reset`.
///
/// Launch at login is turned off here rather than by the eraser: the agent is
/// registered through the plugin, which knows its label.
#[tauri::command]
async fn reset_dev_install(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if !dev_reset::ENABLED {
        return Err("Reset is only available in the development build.".into());
    }
    let _ = app.autolaunch().disable();
    state.models.stop().await;
    dev_reset::schedule(app.path().app_config_dir().ok())?;
    app.exit(0);
    Ok(())
}

/// The version downloaded and waiting for a restart, for a window that opened
/// after the event saying so.
#[tauri::command]
fn update_available() -> Option<String> {
    updates::available()
}

/// "Restart to Update" from the menu bar. Progress is shown in the window's
/// sidebar; a failure brings the window forward so it can be read there.
fn install_update_from_menu(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match updates::install(&app).await {
            Ok(()) => {
                app.state::<AppState>().models.stop().await;
                app.restart();
            }
            Err(_) => present_main_window(&app),
        }
    });
}

#[tauri::command]
async fn model_catalog(state: State<'_, AppState>) -> Result<Vec<ModelStatus>, String> {
    Ok(state.models.catalog().await)
}

/// `prior_text` is what the current session has transcribed so far, so the
/// decoder knows which sentence it is in the middle of. Absent for a phrase
/// with no session behind it: a dropped file, or a retry from Transcripts.
#[tauri::command]
async fn transcribe(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    wav_bytes: Vec<u8>,
    prior_text: Option<String>,
) -> Result<String, String> {
    let _ = app;
    dump_audio(&wav_bytes);
    state
        .engine
        .transcribe(wav_bytes, prior_text.as_deref().unwrap_or(""), "engine")
        .await
}

// --- Meetings ---------------------------------------------------------------

#[tauri::command]
async fn meeting_recorder_status(state: State<'_, AppState>) -> Result<RecorderStatus, String> {
    Ok(state.recorder.status().await)
}

#[tauri::command]
async fn list_meetings(state: State<'_, AppState>) -> Result<Vec<Meeting>, String> {
    state.recorder.list().await
}

#[tauri::command]
async fn get_meeting(state: State<'_, AppState>, id: String) -> Result<MeetingDetail, String> {
    state.recorder.detail(&id).await
}

#[tauri::command]
async fn start_meeting(state: State<'_, AppState>, title: Option<String>) -> Result<Meeting, String> {
    state.recorder.start(title.as_deref().unwrap_or("")).await
}

#[tauri::command]
async fn stop_meeting(state: State<'_, AppState>) -> Result<Meeting, String> {
    state.recorder.stop().await
}

/// Ends the recording and throws it away.
#[tauri::command]
async fn cancel_meeting(state: State<'_, AppState>) -> Result<(), String> {
    state.recorder.cancel().await
}

#[tauri::command]
async fn rename_meeting(state: State<'_, AppState>, id: String, title: String) -> Result<Meeting, String> {
    state.recorder.rename(&id, &title).await
}

#[tauri::command]
async fn rename_meeting_speaker(
    state: State<'_, AppState>,
    id: String,
    label: String,
    name: String,
) -> Result<Meeting, String> {
    state.recorder.rename_speaker(&id, &label, &name).await
}

/// Keeps the user's own notes on a meeting.
#[tauri::command]
async fn set_meeting_memo(state: State<'_, AppState>, id: String, memo: String) -> Result<Meeting, String> {
    state.recorder.set_memo(&id, &memo).await
}

/// Answers a question about a meeting from its transcript; nothing is kept.
#[tauri::command]
async fn ask_meeting(state: State<'_, AppState>, id: String, question: String) -> Result<String, String> {
    state.recorder.ask(&id, &question).await
}

/// Writes the summary again, after speakers were renamed or a key was added.
#[tauri::command]
async fn summarize_meeting(state: State<'_, AppState>, id: String) -> Result<MeetingDetail, String> {
    state.recorder.resummarize(&id).await
}

/// Runs processing again for an interrupted meeting: speakers, playback, summary.
#[tauri::command]
async fn finish_meeting(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.recorder.finish(&id).await
}

/// Tags speakers on a meeting recorded before the speaker tool was installed.
#[tauri::command]
async fn tag_meeting_speakers(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.recorder.tag_speakers(&id).await
}

#[tauri::command]
async fn delete_meeting(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.recorder.delete(&id).await
}

/// Makes a meeting from an audio file. The bytes come as the raw request
/// body rather than a JSON number array, since an hour of audio is a hundred
/// megabytes; the name rides in a header. With `x-extension` the body is the
/// file itself, decoded here by Core Audio; without it, a mono WAV the
/// window decoded (formats Core Audio cannot read, such as Ogg and WebM).
#[tauri::command]
async fn import_meeting_audio(state: State<'_, AppState>, request: tauri::ipc::Request<'_>) -> Result<Meeting, String> {
    let tauri::ipc::InvokeBody::Raw(wav) = request.body() else {
        return Err("The audio did not arrive.".into());
    };
    let title = request
        .headers()
        .get("x-title")
        .and_then(|value| value.to_str().ok())
        .map(|value| percent_encoding::percent_decode_str(value).decode_utf8_lossy().into_owned())
        .unwrap_or_default();
    let samples = match request.headers().get("x-extension").and_then(|value| value.to_str().ok()) {
        Some(extension) => meeting::decode_audio_file(wav, extension).await?,
        None => whisper_cpp::decode_wav(wav)?,
    };
    state.recorder.import(&title, samples).await
}

#[tauri::command]
async fn get_meeting_audio(state: State<'_, AppState>, id: String) -> Result<Vec<u8>, String> {
    state.recorder.audio(&id).await
}

/// Copies a meeting's recording into Downloads as "<title> – <date time>.wav"
/// and shows it in Finder. Downloads rather than a save panel, for the same
/// reasons as `save_dictation_audio`; the name is made here from the title
/// and the meeting's own start time, and made unique if one is already there.
#[tauri::command]
async fn export_meeting_audio(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<String, String> {
    let meeting = state.recorder.meeting(&id).await?;
    let source = state.recorder.audio_path(&id).await?;
    let dir = app
        .path()
        .download_dir()
        .map_err(|_| "Could not find the Downloads folder.".to_string())?;
    let stem = export_file_stem(&format!(
        "{} – {}",
        meeting.title,
        meetings::local_stamp(meeting.created_at)
    ));
    let path = unused_path(&dir, &stem);
    std::fs::copy(&source, &path).map_err(|error| format!("Could not save the audio: {error}"))?;
    let _ = app.opener().reveal_item_in_dir(&path);
    Ok(path.to_string_lossy().into_owned())
}

/// The Wave Bar finished showing a notice.
#[tauri::command]
async fn overlay_notice_done(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.notice_done().await;
    Ok(())
}

/// Asks macOS for permission to hear the other side of a call.
#[tauri::command]
async fn probe_system_audio(state: State<'_, AppState>) -> Result<String, String> {
    state.recorder.probe_system_audio().await
}

/// Brings the window up on the live meeting; the meeting panel calls this.
#[tauri::command]
async fn show_meetings(app: tauri::AppHandle) -> Result<(), String> {
    present_main_window_on(&app, "open-meetings", "show".into());
    Ok(())
}

/// The meeting the transcript window shows when it is not the one recording:
/// set from a meeting's page, cleared by the pill, which always means the live one.
static MEETING_PANEL_TARGET: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn set_meeting_panel_target(id: Option<String>) {
    if let Ok(mut target) = MEETING_PANEL_TARGET.lock() {
        *target = id;
    }
}

/// Which meeting the transcript window should show; none means the recording.
#[tauri::command]
fn meeting_panel_target() -> Option<String> {
    MEETING_PANEL_TARGET.lock().ok().and_then(|target| target.clone())
}

/// Opens the transcript window on one meeting, from that meeting's page.
#[tauri::command]
async fn show_meeting_panel(app: tauri::AppHandle, id: String) -> Result<(), String> {
    set_meeting_panel_target(Some(id));
    let settings = app.state::<AppState>().settings.lock().await.value();
    let handle = app.clone();
    app.run_on_main_thread(move || open_meeting_panel(&handle, &settings))
        .map_err(|error| error.to_string())
}

/// Opens or closes the live transcript window; the meeting pill calls this.
#[tauri::command]
async fn toggle_meeting_panel(app: tauri::AppHandle) -> Result<(), String> {
    set_meeting_panel_target(None);
    let settings = app.state::<AppState>().settings.lock().await.value();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let open = handle.get_webview_window(MEETING_PANEL_LABEL).is_some_and(|panel| {
            matches!(panel.is_visible(), Ok(true)) && !matches!(panel.is_minimized(), Ok(true))
        });
        if open {
            close_meeting_panel(&handle);
        } else {
            open_meeting_panel(&handle, &settings);
        }
    })
    .map_err(|error| error.to_string())
}

/// Hides the transcript window, remembering where it was. Closing it never
/// stops the recording; only Stop does.
pub(crate) fn close_meeting_panel(app: &tauri::AppHandle) {
    let Some(panel) = app.get_webview_window(MEETING_PANEL_LABEL) else {
        return;
    };
    if matches!(panel.is_visible(), Ok(true)) {
        remember_meeting_panel(app, &panel);
    }
    let _ = panel.hide();
}

/// Saves the window's frame so the next meeting opens it where it was left.
fn remember_meeting_panel(app: &tauri::AppHandle, panel: &tauri::WebviewWindow) {
    if matches!(panel.is_minimized(), Ok(true)) || matches!(panel.is_maximized(), Ok(true)) {
        return;
    }
    let (Ok(position), Ok(size)) = (panel.outer_position(), panel.inner_size()) else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let next = {
            let mut store = state.settings.lock().await;
            let mut settings = store.value();
            settings.meeting_panel_frame = Some([position.x, position.y, size.width as i32, size.height as i32]);
            store.update(settings)
        };
        let _ = app.emit("settings-changed", &next);
    });
}

fn open_meeting_panel(app: &tauri::AppHandle, settings: &AppSettings) {
    let panel = match app.get_webview_window(MEETING_PANEL_LABEL) {
        Some(panel) => panel,
        None => match build_meeting_panel(app) {
            Ok(panel) => {
                place_meeting_panel(app, &panel, settings);
                let _ = panel.set_content_protected(settings.hide_from_screen_share);
                panel
            }
            Err(error) => {
                eprintln!("Could not build the meeting panel: {error}");
                return;
            }
        },
    };
    let _ = panel.unminimize();
    // Shown without activating Waveform, so its main window stays where it
    // is behind the call.
    let _ = panel.show();
    let _ = app.emit_to(MEETING_PANEL_LABEL, "meeting-panel", "open");
}

/// Where the user last left the window, or else docked to the right edge of
/// the display the pill is on.
fn place_meeting_panel(app: &tauri::AppHandle, panel: &tauri::WebviewWindow, settings: &AppSettings) {
    if let Some([x, y, width, height]) = settings.meeting_panel_frame {
        let _ = panel.set_size(tauri::PhysicalSize::new(width.max(1) as u32, height.max(1) as u32));
        let _ = panel.set_position(tauri::PhysicalPosition::new(x, y));
        return;
    }
    let monitor = app
        .get_webview_window(MEETING_PILL_LABEL)
        .and_then(|pill| pill.current_monitor().ok().flatten())
        .or_else(|| panel.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return;
    };
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let min_width = (MEETING_PANEL_MIN_WIDTH as f64 * scale) as u32;
    let (x, y, width, height) = meeting_panel_frame(
        area.position.x,
        area.position.y,
        area.size.width,
        area.size.height,
        min_width,
    );
    // `set_size` is the content; the title bar is drawn over it, so the
    // outer frame is the same and fills the work area exactly.
    let _ = panel.set_size(tauri::PhysicalSize::new(width, height));
    let _ = panel.set_position(tauri::PhysicalPosition::new(x, y));
}

/// The right quarter of a work area, full height, in physical pixels.
fn meeting_panel_frame(x: i32, y: i32, width: u32, height: u32, min_width: u32) -> (i32, i32, u32, u32) {
    let panel_width = (width / 4).max(min_width).min(width);
    (x + (width - panel_width) as i32, y, panel_width, height)
}

/// Built on first open rather than at launch: most sessions never record.
///
/// An ordinary window, with traffic lights, that can be moved, resized,
/// minimised and zoomed. It floats above the call so the transcript stays in
/// view, and closing it only hides it.
fn build_meeting_panel(app: &tauri::AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let panel = WebviewWindowBuilder::new(
        app,
        MEETING_PANEL_LABEL,
        WebviewUrl::App("meeting-panel.html".into()),
    )
    .title("Meeting transcript");
    #[cfg(target_os = "macos")]
    let panel = panel
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    let panel = panel
    .min_inner_size(MEETING_PANEL_MIN_WIDTH as f64, 360.0)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(false)
    .visible(false)
    .build()?;
    let handle = app.clone();
    panel.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            close_meeting_panel(&handle);
        }
    });
    Ok(panel)
}

/// Puts the meeting pill up while a meeting records, and takes it down after.
/// The recorder calls this whenever recording starts or stops.
pub(crate) fn set_meeting_pill(app: &tauri::AppHandle, recording: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let settings = match app.try_state::<AppState>() {
            Some(state) => state.settings.lock().await.value(),
            None => return,
        };
        let handle = app.clone();
        // Built and reclassed into an `NSPanel` on the main thread.
        let _ = app.run_on_main_thread(move || {
            if !recording {
                if let Some(pill) = handle.get_webview_window(MEETING_PILL_LABEL) {
                    let _ = pill.hide();
                }
                return;
            }
            let pill = match handle.get_webview_window(MEETING_PILL_LABEL) {
                Some(pill) => pill,
                None => match build_meeting_pill(&handle) {
                    Ok(pill) => {
                        // After the `NSPanel` reclass, so nothing it does can
                        // put the window back into shares.
                        let _ = pill.set_content_protected(settings.hide_from_screen_share);
                        pill
                    }
                    Err(error) => {
                        eprintln!("Could not build the meeting pill: {error}");
                        return;
                    }
                },
            };
            place_meeting_pill(&pill, &settings);
            let _ = pill.show();
        });
    });
}

/// Lets the meeting pill and transcript window into screen shares, or keeps
/// them out. Applies to whichever are already built; each is built with the
/// setting in force.
///
/// Sets `NSWindow.sharingType`, which capture through the legacy
/// CoreGraphics path honours. Newer macOS versions let ScreenCaptureKit
/// capture such windows anyway, so this is best effort, not a guarantee.
fn set_meeting_windows_shareable(app: &tauri::AppHandle, shareable: bool) {
    for label in [MEETING_PILL_LABEL, MEETING_PANEL_LABEL] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.set_content_protected(!shareable);
        }
    }
}

/// From where the user last left it, or the top centre of the main display.
fn place_meeting_pill(pill: &tauri::WebviewWindow, settings: &AppSettings) {
    if let (Some(x), Some(y)) = (settings.meeting_pill_x, settings.meeting_pill_y) {
        let _ = pill.set_position(tauri::PhysicalPosition::new(x, y));
        return;
    }
    let Ok(Some(monitor)) = pill.primary_monitor() else {
        return;
    };
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let width = (MEETING_PILL_WIDTH * scale) as i32;
    let x = area.position.x + (area.size.width as i32 - width) / 2;
    let y = area.position.y + (MEETING_PILL_TOP_MARGIN * scale) as i32;
    let _ = pill.set_position(tauri::PhysicalPosition::new(x, y));
}

fn build_meeting_pill(app: &tauri::AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let pill = WebviewWindowBuilder::new(
        app,
        MEETING_PILL_LABEL,
        WebviewUrl::App("meeting-pill.html".into()),
    )
    .title("Meeting recording")
    .inner_size(MEETING_PILL_WIDTH, MEETING_PILL_HEIGHT)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(false)
    .always_on_top(true)
    .visible_on_all_workspaces(true)
    .skip_taskbar(true)
    // Like the HUD: pressing Stop must not bring Waveform forward over the
    // call, and a pill that took keys would take a dictated paste too.
    .focusable(false)
    .focused(false)
    .accept_first_mouse(true)
    .visible(false)
    .build()?;
    if let Err(reason) = panel::make_non_activating(&pill) {
        eprintln!("Meeting pill stayed an ordinary window, so clicking it will focus Waveform: {reason}");
    }
    Ok(pill)
}

/// The pill is dragged from its page in screen points, as the HUD is; see
/// `begin_overlay_drag`.
#[tauri::command]
async fn begin_meeting_pill_drag(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Some(pill) = app.get_webview_window(MEETING_PILL_LABEL) {
        if let Ok(position) = pill.outer_position() {
            let scale = pill.scale_factor().unwrap_or(1.0);
            let logical = position.to_logical::<f64>(scale);
            *state.drag_origin.lock().await = Some((logical.x, logical.y));
        }
    }
    Ok(())
}

#[tauri::command]
async fn drag_meeting_pill(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    delta_x: f64,
    delta_y: f64,
) -> Result<(), String> {
    let origin = *state.drag_origin.lock().await;
    let Some((x, y)) = origin else { return Ok(()) };
    if let Some(pill) = app.get_webview_window(MEETING_PILL_LABEL) {
        let _ = pill.set_position(tauri::LogicalPosition::new(x + delta_x, y + delta_y));
    }
    Ok(())
}

/// Puts the pill where it was let go and remembers that for the next meeting.
#[tauri::command]
async fn end_meeting_pill_drag(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    delta_x: f64,
    delta_y: f64,
) -> Result<(), String> {
    let origin = state.drag_origin.lock().await.take();
    let Some(pill) = app.get_webview_window(MEETING_PILL_LABEL) else {
        return Ok(());
    };
    if let Some((x, y)) = origin {
        let _ = pill.set_position(tauri::LogicalPosition::new(x + delta_x, y + delta_y));
    }
    let Ok(position) = pill.outer_position() else {
        return Ok(());
    };
    let next = {
        let mut store = state.settings.lock().await;
        let mut settings = store.value();
        settings.meeting_pill_x = Some(position.x);
        settings.meeting_pill_y = Some(position.y);
        store.update(settings)
    };
    let _ = app.emit("settings-changed", &next);
    Ok(())
}

#[tauri::command]
async fn install_diarizer(state: State<'_, AppState>) -> Result<(), String> {
    state.recorder.install_diarizer().await
}

#[tauri::command]
async fn cancel_diarizer_install(state: State<'_, AppState>) -> Result<(), String> {
    state.recorder.cancel_diarizer_install();
    Ok(())
}

#[tauri::command]
async fn remove_diarizer(state: State<'_, AppState>) -> Result<(), String> {
    state.recorder.remove_diarizer().await
}

// --- Dictionary -------------------------------------------------------------

#[tauri::command]
async fn get_dictionary(state: State<'_, AppState>) -> Result<Vec<Term>, String> {
    state.dictionary.lock().await.terms()
}

/// Adds a term the user typed, or one they accepted from a correction.
#[tauri::command]
async fn add_dictionary_term(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    text: String,
    heard_as: Vec<String>,
    learned: Option<bool>,
) -> Result<Vec<Term>, String> {
    let source = if learned.unwrap_or(false) {
        dictionary::Source::Learned
    } else {
        dictionary::Source::Manual
    };
    let terms = state.dictionary.lock().await.add(&text, &heard_as, source)?;
    let _ = app.emit("dictionary-changed", &terms);
    Ok(terms)
}

#[tauri::command]
async fn update_dictionary_term(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: i64,
    text: String,
    heard_as: Vec<String>,
) -> Result<Vec<Term>, String> {
    let terms = state.dictionary.lock().await.update(id, &text, &heard_as)?;
    let _ = app.emit("dictionary-changed", &terms);
    Ok(terms)
}

#[tauri::command]
async fn remove_dictionary_term(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<Vec<Term>, String> {
    let terms = state.dictionary.lock().await.remove(id)?;
    let _ = app.emit("dictionary-changed", &terms);
    Ok(terms)
}

/// Adds every term in a pasted list, comma or line separated. Existing terms
/// are kept; nothing is removed by an import.
#[tauri::command]
async fn import_dictionary(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> Result<Vec<Term>, String> {
    let mut dictionary = state.dictionary.lock().await;
    let mut terms = dictionary.terms()?;
    for term in split_terms(&text) {
        terms = dictionary.add(&term, &[], dictionary::Source::Manual)?;
    }
    let _ = app.emit("dictionary-changed", &terms);
    Ok(terms)
}

/// The user did not want this correction learned.
#[tauri::command]
async fn decline_dictionary_suggestion(
    state: State<'_, AppState>,
    suggestion: Suggestion,
) -> Result<(), String> {
    state.dictionary.lock().await.decline(&suggestion)
}

/// Terms out of a pasted list: commas and line breaks separate them.
fn split_terms(text: &str) -> Vec<String> {
    text.split([',', '\n', ';'])
        .map(|term| term.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|term| !term.is_empty())
        .collect()
}

/// The lines held, for a page that has just opened.
#[tauri::command]
async fn get_logs(state: State<'_, AppState>) -> Result<Vec<logs::LogLine>, String> {
    Ok(state.logs.all())
}

#[tauri::command]
async fn clear_logs(state: State<'_, AppState>) -> Result<(), String> {
    state.logs.clear();
    Ok(())
}

/// Lets a window write into the same log.
///
/// The microphone lives in the overlay, so the numbers that explain a silent
/// dictation -- how many blocks arrived, how loud, against what threshold --
/// are only known there.
#[tauri::command]
async fn append_log(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    level: String,
    source: String,
    message: String,
) -> Result<(), String> {
    state.logs.push(&app, &level, &source, message);
    Ok(())
}

/// Writes each phrase to disk when `WAVEFORM_DUMP_AUDIO` names a directory.
///
/// For when an engine reports silence and the meter says otherwise: those two
/// read the microphone through different nodes, so only the bytes actually sent
/// settle which one is lying. Off unless asked for, and audio is never
/// otherwise written anywhere.
fn dump_audio(wav: &[u8]) {
    let Some(dir) = std::env::var_os("WAVEFORM_DUMP_AUDIO") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis())
        .unwrap_or(0);
    let path = dir.join(format!("phrase-{stamp}.wav"));
    if std::fs::write(&path, wav).is_ok() {
        eprintln!("waveform: wrote {} bytes to {}", wav.len(), path.display());
    }
}

/// WKWebView drives its own microphone prompt from the bundle's usage
/// description, so there is nothing to request here; getUserMedia surfaces any
/// refusal itself.
#[tauri::command]
fn request_microphone() -> MicrophoneResult {
    MicrophoneResult {
        granted: true,
        status: "granted".into(),
    }
}

#[tauri::command]
async fn start_native_capture(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let name = state.settings.lock().await.value().microphone_device_name;
    let capture = state.capture.clone();
    tokio::task::spawn_blocking(move || capture.start(&app, &name))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn stop_native_capture(state: State<'_, AppState>) -> Result<(), String> {
    let capture = state.capture.clone();
    tokio::task::spawn_blocking(move || capture.stop())
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn toggle_dictation(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.toggle_from_app().await;
    Ok(())
}

#[tauri::command]
async fn start_overlay_dictation(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.start_from_overlay().await;
    Ok(())
}

#[tauri::command]
async fn accept_dictation(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.accept_from_overlay().await;
    Ok(())
}

#[tauri::command]
async fn polish_dictation(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.stop_and_polish().await;
    Ok(())
}

#[tauri::command]
async fn cancel_dictation(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.cancel_from_app().await;
    Ok(())
}

#[tauri::command]
async fn retry_dictation(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.retry_from_app().await;
    Ok(())
}

#[tauri::command]
async fn dismiss_dictation_retry(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.dismiss_retry_from_app().await;
    Ok(())
}

#[tauri::command]
async fn preview_indicator(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.preview_indicator().await;
    Ok(())
}

#[tauri::command]
async fn report_dictation_state(
    state: State<'_, AppState>,
    status: DictationStatus,
) -> Result<(), String> {
    state.dictation.on_overlay_state(status).await;
    Ok(())
}

#[tauri::command]
async fn report_dictation_clip(
    state: State<'_, AppState>,
    clip: dictation::DictationClip,
) -> Result<(), String> {
    state.dictation.on_overlay_clip(clip.wav_bytes).await;
    Ok(())
}

#[tauri::command]
async fn report_dictation_phrase(
    state: State<'_, AppState>,
    phrase: DictationPhrase,
) -> Result<(), String> {
    state.dictation.on_overlay_phrase(phrase).await;
    Ok(())
}

#[tauri::command]
async fn report_dictation_pause(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.on_overlay_pause().await;
    Ok(())
}

#[tauri::command]
async fn get_hotkey_status(state: State<'_, AppState>) -> Result<HotkeyStatus, String> {
    state.dictation.refresh_permissions().await;
    Ok(state.dictation.status().await)
}

#[tauri::command]
async fn request_hotkey_permission(
    state: State<'_, AppState>,
    scope: String,
) -> Result<(), String> {
    if scope != "accessibility" && scope != "input-monitoring" {
        return Ok(());
    }
    state.dictation.request_permission(&scope).await;
    Ok(())
}

#[tauri::command]
async fn open_privacy_settings(app: tauri::AppHandle, pane: String) -> Result<(), String> {
    let anchor = match pane.as_str() {
        "accessibility" => "Privacy_Accessibility",
        "input-monitoring" => "Privacy_ListenEvent",
        "microphone" => "Privacy_Microphone",
        "audio-capture" => "Privacy_AudioCapture",
        _ => return Ok(()),
    };
    #[cfg(target_os = "macos")]
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{anchor}");
    // Windows gates only the microphone; the rest have no settings page.
    #[cfg(windows)]
    let url = {
        let _ = anchor;
        "ms-settings:privacy-microphone".to_string()
    };
    let _ = app.opener().open_url(url, None::<&str>);
    Ok(())
}

/// Every local polish model, and whether it is on this machine.
#[tauri::command]
async fn polish_model_catalog(state: State<'_, AppState>) -> Result<Vec<LocalModelStatus>, String> {
    let selected = state.settings.lock().await.value().local_model_id;
    Ok(local_llm::catalog(&selected))
}

/// Fetches one, with the row saying how far it has got.
#[tauri::command]
async fn download_polish_model(state: State<'_, AppState>, model_id: String) -> Result<(), String> {
    let outcome = state.polish_downloads.download(&model_id).await;
    if outcome.is_ok() {
        let settings = state.settings.lock().await.value();
        // The launch warm skipped this file because it was not here yet. Doing
        // it now puts the wait on the download they just watched, rather than
        // on the first dictation.
        if settings.polish_engine == "local" && settings.local_model_id == model_id {
            state.rewriter.engine_changed().await;
        }
    }
    outcome
}

/// Deletes a polish weight file the app fetched.
#[tauri::command]
async fn delete_polish_model(state: State<'_, AppState>, model_id: String) -> Result<(), String> {
    state.rewriter.unload_local_if(&model_id).await;
    local_llm::delete_weights(&model_id)
}

/// Stops an in-flight polish download.
#[tauri::command]
async fn cancel_polish_model_download(state: State<'_, AppState>) -> Result<(), String> {
    state.polish_downloads.cancel();
    Ok(())
}

#[tauri::command]
async fn get_ai_status(state: State<'_, AppState>) -> Result<AiStatus, String> {
    Ok(state.rewriter.status().await)
}

#[tauri::command]
async fn set_openrouter_key(state: State<'_, AppState>, key: String) -> Result<AiStatus, String> {
    Ok(state.rewriter.set_key(&key).await)
}

#[tauri::command]
async fn clear_openrouter_key(state: State<'_, AppState>) -> Result<AiStatus, String> {
    Ok(state.rewriter.clear_key().await)
}

#[tauri::command]
async fn polish_selection(state: State<'_, AppState>) -> Result<(), String> {
    state.dictation.polish_selection().await;
    Ok(())
}

/// The HUD reports which part of its window is the pill; see `watch_overlay_hover`.
#[tauri::command]
async fn set_overlay_hit_region(
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if let Ok(mut region) = state.overlay_hit_region.lock() {
        *region = Some((x, y, width, height));
    }
    Ok(())
}

#[tauri::command]
async fn begin_overlay_drag(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Some(overlay) = app.get_webview_window(OVERLAY_LABEL) {
        if let Ok(position) = overlay.outer_position() {
            // Logical, because that is what the deltas are: the HUD measures
            // them from `screenX`, which WebKit reports in CSS pixels. Keeping
            // the origin physical meant adding points to device pixels, and on
            // a Retina display the pill tracked the pointer at half speed.
            let scale = overlay.scale_factor().unwrap_or(1.0);
            let logical = position.to_logical::<f64>(scale);
            *state.drag_origin.lock().await = Some((logical.x, logical.y));
        }
    }
    Ok(())
}

#[tauri::command]
async fn drag_overlay(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    delta_x: f64,
    delta_y: f64,
) -> Result<(), String> {
    let origin = *state.drag_origin.lock().await;
    let Some((x, y)) = origin else { return Ok(()) };
    if let Some(overlay) = app.get_webview_window(OVERLAY_LABEL) {
        // Absolute from the origin rather than relative to the last move, so a
        // dropped event cannot leave the pill behind the pointer for good --
        // and logical throughout, so it moves exactly as far as the hand does.
        let _ = overlay.set_position(tauri::LogicalPosition::new(x + delta_x, y + delta_y));
    }
    Ok(())
}

#[tauri::command]
async fn end_overlay_drag(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    delta_x: f64,
    delta_y: f64,
) -> Result<AppSettings, String> {
    let origin = state.drag_origin.lock().await.take();
    let Some(overlay) = app.get_webview_window(OVERLAY_LABEL) else {
        return Ok(state.settings.lock().await.value());
    };
    // The last position, applied here rather than by a `drag_overlay` racing
    // this command: both are spawned futures, and the one that saved could run
    // first. The pill would then come to rest a frame short of the pointer and
    // that is what got written down.
    if let Some((x, y)) = origin {
        let _ = overlay.set_position(tauri::LogicalPosition::new(x + delta_x, y + delta_y));
    }
    let Ok(position) = overlay.outer_position() else {
        return Ok(state.settings.lock().await.value());
    };

    let next = {
        let mut store = state.settings.lock().await;
        let mut settings = store.value();
        settings.overlay_x = Some(position.x);
        settings.overlay_y = Some(position.y);
        settings.overlay_cx = Some(OVERLAY_PILL_CX);
        settings.overlay_cy = Some(OVERLAY_PILL_CY);
        store.update(settings)
    };
    let _ = app.emit("settings-changed", &next);
    Ok(next)
}

/// Positions the overlay from saved coordinates, or centres it on a screen edge.
pub fn place_overlay(overlay: &tauri::WebviewWindow, settings: &AppSettings) {
    if let (Some(x), Some(y)) = (settings.overlay_x, settings.overlay_y) {
        // What the user dragged into place is the pill, not the window around
        // it. Saved is the window's corner, so moving the pill within the
        // window has to be undone here or the pill drifts each time the layout
        // changes.
        let scale = overlay.scale_factor().unwrap_or(1.0);
        let saved_cx = settings.overlay_cx.unwrap_or(LEGACY_PILL_CX);
        let saved_cy = settings.overlay_cy.unwrap_or(LEGACY_PILL_CY);
        let nudge = if settings.overlay_cy.is_none() {
            OVERLAY_PILL_NUDGE
        } else {
            0.0
        };
        let dx = ((OVERLAY_PILL_CX - saved_cx) * scale).round() as i32;
        let dy = ((OVERLAY_PILL_CY - saved_cy - nudge) * scale).round() as i32;
        let _ = overlay.set_position(tauri::PhysicalPosition::new(x - dx, y - dy));
        return;
    }
    position_on_active_display(overlay, &settings.overlay_placement);
}

/// Puts the overlay on whichever display the pointer is on.
fn position_on_active_display(overlay: &tauri::WebviewWindow, placement: &str) {
    let Ok(Some(monitor)) = overlay.primary_monitor() else {
        return;
    };
    let size = monitor.size();
    let position = monitor.position();
    let scale = monitor.scale_factor();

    let width = (OVERLAY_WIDTH * scale) as i32;
    let height = (OVERLAY_HEIGHT * scale) as i32;
    let margin = (EDGE_MARGIN * scale) as i32;

    let x = position.x + (size.width as i32 - width) / 2;
    let y = if placement == "top" {
        position.y + margin
    } else {
        position.y + size.height as i32 - height - margin
    };
    let _ = overlay.set_position(tauri::PhysicalPosition::new(x, y));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// `crash.log` beside the settings: the one place a failure that ends the
/// process can still be read afterwards. Holds panics and crash-guard notes
/// only -- messages and source locations, never anything that was dictated.
fn crash_log_path() -> Option<PathBuf> {
    paths::waveform_home().map(|home| home.join("crash.log"))
}

fn write_crash_note(note: &str) {
    use std::io::Write;
    let Some(path) = crash_log_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "[{}] v{} {note}", unix_millis(), env!("CARGO_PKG_VERSION"));
    }
}

/// Records every panic before the default handler runs. A panic on the main
/// thread aborts the app with nothing on screen, and on Windows there is no
/// terminal to have printed it to.
fn install_panic_log() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        write_crash_note(&format!(
            "panic on thread {}: {info}",
            thread.name().unwrap_or("unnamed")
        ));
        default(info);
    }));
}

pub fn run() {
    install_panic_log();
    let started_at_login = std::env::args_os().any(|arg| arg == AUTOSTART_ARG);
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        // Remembers the main window's size and position, but never restores
        // visibility: setup decides whether to show it based on the launch source.
        // The overlay is excluded: it is placed deliberately and its position
        // is already persisted in settings. So is the meeting pill, for the
        // same reason, and the meeting panel, whose frame is kept in settings
        // so its first opening can dock it to the screen edge.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        - tauri_plugin_window_state::StateFlags::VISIBLE,
                )
                .with_denylist(&[OVERLAY_LABEL, MEETING_PANEL_LABEL, MEETING_PILL_LABEL])
                .build(),
        )
        .menu(build_app_menu)
        .on_menu_event(|app, event| handle_menu_action(app.app_handle(), event.id().as_ref()))
        .setup(move |app| {
            let user_data = user_data_dir(app.handle());
            std::fs::create_dir_all(&user_data).ok();

            let settings = Arc::new(Mutex::new(SettingsStore::load(user_data.clone())));
            let opened = store::Database::open(&user_data);
            let stats = Arc::new(Mutex::new(StatsStore::new(opened.database.clone())));
            let history = Arc::new(Mutex::new(HistoryStore::new(opened.database.clone())));
            let dictionary = Arc::new(Mutex::new(DictionaryStore::new(opened.database.clone())));
            let meetings = Arc::new(Mutex::new(MeetingsStore::new(opened.database)));
            let initial = tauri::async_runtime::block_on(settings.lock()).value();
            apply_theme(app.handle(), &initial.theme);
            let selected = initial.model_id.clone();

            // The one release before this kept a comma list in settings. It
            // becomes terms once, and the field is cleared so this does not
            // run again -- and so the list is not primed twice.
            let mut opened_notes = opened.notes;
            if !initial.speech_vocabulary.trim().is_empty() {
                let imported = split_terms(&initial.speech_vocabulary);
                let mut store = tauri::async_runtime::block_on(dictionary.lock());
                let mut outcome = Ok(());
                for term in &imported {
                    if let Err(error) = store.add(term, &[], dictionary::Source::Manual) {
                        outcome = Err(error);
                        break;
                    }
                }
                drop(store);
                match outcome {
                    Ok(()) => {
                        let mut patch = initial.clone();
                        patch.speech_vocabulary = String::new();
                        tauri::async_runtime::block_on(settings.lock()).update(patch);
                        opened_notes.push(format!(
                            "moved {} vocabulary term(s) from settings into the dictionary",
                            imported.len()
                        ));
                    }
                    Err(error) => opened_notes.push(format!(
                        "the vocabulary setting was left in place: {error}"
                    )),
                }
            }

            let logs = Arc::new(logs::Logs::new());
            logs.info(
                app.handle(),
                "app",
                format!("Waveform {} starting, model {selected}", app.package_info().version),
            );
            for note in &opened_notes {
                logs.info(app.handle(), "store", note.clone());
            }
            // A meeting left recording by a crash is closed as it stands.
            match tauri::async_runtime::block_on(meetings.lock()).close_abandoned() {
                Ok(0) | Err(_) => {}
                Ok(count) => logs.info(
                    app.handle(),
                    "meeting",
                    format!("closed {count} meeting(s) left recording by a previous run"),
                ),
            }

            // Old recordings are deleted on launch and every quarter hour
            // after, per "Keep audio for".
            {
                let app = app.handle().clone();
                let (settings, history, meetings, logs) =
                    (settings.clone(), history.clone(), meetings.clone(), logs.clone());
                tauri::async_runtime::spawn(async move {
                    loop {
                        let current = settings.lock().await.value();
                        let swept = {
                            let mut history = history.lock().await;
                            let mut meetings = meetings.lock().await;
                            retention::sweep(&current, &mut history, &mut meetings, retention::now_ms())
                        };
                        match swept {
                            Ok((0, 0)) => {}
                            Ok((dictations, meetings_dropped)) => {
                                logs.info(
                                    &app,
                                    "retention",
                                    format!(
                                        "deleted audio older than {} day(s): {dictations} dictation(s), {meetings_dropped} meeting(s)",
                                        current.keep_audio_days
                                    ),
                                );
                                if dictations > 0 {
                                    if let Ok(entries) = history.lock().await.entries() {
                                        let _ = app.emit("history-changed", &entries);
                                    }
                                }
                                if meetings_dropped > 0 {
                                    let _ = app.emit_to(MAIN_LABEL, "meetings-changed", ());
                                }
                            }
                            Err(error) => logs.error(&app, "retention", error),
                        }
                        tokio::time::sleep(retention::SWEEP_EVERY).await;
                    }
                });
            }

            let handle = app.handle().clone();
            let recorder = logs.clone();
            let models = Arc::new(ModelServer::new(
                user_data,
                project_root(),
                app.path().resource_dir().ok(),
                selected.clone(),
                Box::new(move |event: ModelEvent| {
                    // Every stage the engine reports, said once where it can be
                    // read afterwards. Downloading is skipped: it arrives four
                    // times a second and would bury everything else.
                    if event.stage != "downloading" {
                        recorder.push(
                            &handle,
                            if event.stage == "error" { "error" } else { "info" },
                            "engine",
                            format!("{} — {}", event.stage, event.message),
                        );
                    }
                    let _ = handle.emit("model-event", event);
                }),
            ));

            let polish_handle = app.handle().clone();
            let polish_log = logs.clone();
            let polish_downloads = Arc::new(LocalDownloads::new(Box::new(move |event: ModelEvent| {
                // Downloading is skipped for the same reason as the speech
                // engine's: it arrives four times a second.
                if event.stage != "downloading" {
                    polish_log.push(
                        &polish_handle,
                        if event.stage == "error" { "error" } else { "info" },
                        "polish",
                        format!("{} — {}", event.stage, event.message),
                    );
                }
                // Its own event rather than the speech engine's: the AI page
                // draws these rows, and a progress message aimed at a model id
                // the Models page has never heard of would land nowhere.
                let _ = polish_handle.emit("polish-model-event", event);
            })));

            let rewriter = Rewriter::new(settings.clone());
            // A dictation that is always polished will want the local model
            // within seconds of the first phrase; loading it now costs nobody
            // a wait.
            let warming = rewriter.clone();
            tauri::async_runtime::spawn(async move { warming.warm_at_launch().await });

            let engine = Engine {
                app: app.handle().clone(),
                logs: logs.clone(),
                settings: settings.clone(),
                dictionary: dictionary.clone(),
                models: models.clone(),
            };
            let tap_helper = meeting::find_tap_helper(
                app.path().resource_dir().ok().as_deref(),
                &project_root(),
            );
            if tap_helper.is_none() {
                logs.info(
                    app.handle(),
                    "meeting",
                    "no audio tap helper found; meetings will record the microphone only",
                );
            }
            let recorder = Arc::new(Recorder::new(
                app.handle().clone(),
                logs.clone(),
                meetings.clone(),
                engine.clone(),
                rewriter.clone(),
                history.clone(),
                tap_helper,
            ));
            let notices = Arc::new(std::sync::Mutex::new(None::<Arc<Dictation>>));
            {
                let notices = notices.clone();
                recorder.set_notifier(Box::new(move |text: String, duration_ms: u64| {
                    let Some(dictation) = notices.lock().ok().and_then(|slot| slot.clone()) else {
                        return;
                    };
                    tauri::async_runtime::spawn(async move {
                        dictation
                            .notice(Notice {
                                text,
                                duration_ms,
                                action: None,
                            })
                            .await;
                    });
                }));
            }
            let dictation = Dictation::new(
                app.handle().clone(),
                logs.clone(),
                settings.clone(),
                stats.clone(),
                history.clone(),
                dictionary.clone(),
                rewriter.clone(),
                models.clone(),
            );

            if let Ok(mut slot) = notices.lock() {
                *slot = Some(dictation.clone());
            }

            app.manage(AppState {
                settings,
                logs,
                stats,
                history,
                dictionary,
                engine,
                recorder,
                models: models.clone(),
                dictation: dictation.clone(),
                rewriter,
                polish_downloads,
                drag_origin: Mutex::new(None),
                quitting_after_stop: AtomicBool::new(false),
                hide_dock_when_closed: AtomicBool::new(initial.hide_dock_when_closed),
                main_window_ready: AtomicBool::new(false),
                main_window_pending: StdMutex::new(None),
                main_window_frame: StdMutex::new(None),
                microphones: StdMutex::new(Vec::new()),
                overlay_hovered_at: AtomicU64::new(0),
                overlay_hit_region: StdMutex::new(None),
                capture: Arc::new(mic::NativeCapture::new()),
            });

            build_overlay_window(app.handle())?;
            watch_overlay_hover(app.handle().clone());

            set_launch_at_login(app.handle(), initial.launch_at_login);
            if initial.show_flow_bar_always {
                let dictation = dictation.clone();
                tauri::async_runtime::spawn(async move {
                    dictation.apply_flow_bar_setting().await;
                });
            }

            let root = project_root();
            tauri::async_runtime::spawn(async move {
                dictation.initialize(root).await;
            });

            if initial.menu_bar_icon {
                build_tray(app.handle())?;
            }

            // The main window is not built here: `present_main_window` builds
            // it when it is wanted, so a launch at login costs no web process.

            // The Exit event covers a normal quit, but a terminated or crashed
            // app would leave the engine running -- it is a separate process
            // and does not notice its parent going away.
            let engine = models.clone();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                #[cfg(unix)]
                {
                    use tokio::signal::unix::{signal, SignalKind};
                    let Ok(mut terminate) = signal(SignalKind::terminate()) else {
                        return;
                    };
                    let Ok(mut interrupt) = signal(SignalKind::interrupt()) else {
                        return;
                    };
                    tokio::select! {
                        _ = terminate.recv() => {}
                        _ = interrupt.recv() => {}
                    }
                }
                #[cfg(windows)]
                {
                    if tokio::signal::ctrl_c().await.is_err() {
                        return;
                    }
                }
                handle.state::<AppState>().dictation.stop_typing();
                // Bounded, and then leave regardless. stop() takes the same
                // locks as a dictation in flight, so a phrase mid-transcription
                // can hold it long enough to look like a hang -- and an app
                // that ignores SIGTERM is one that pnpm app cannot replace,
                // which is how a rebuilt bundle ends up watching the old
                // process keep running.
                let _ = tokio::time::timeout(std::time::Duration::from_secs(3), engine.stop()).await;
                release_models(&handle.state::<AppState>());
                std::process::exit(0);
            });

            resources::spawn_monitor(app.handle().clone(), models.clone());
            updates::spawn_checks(app.handle().clone());

            // Load the engine at launch so the first dictation is not the thing
            // that waits for it.
            //
            // Not if the last load took the app down with it: that would make
            // every launch crash the same way. The model then loads on first
            // use instead, where a second failure is at least tied to a key
            // press and not to opening the app.
            if let Some(model_id) = model_server::load_crashed_last_time() {
                eprintln!("{model_id} did not finish loading last time; not loading it at launch");
                write_crash_note(&format!(
                    "{model_id} did not finish loading last time; skipped loading it at launch"
                ));
            } else {
                tauri::async_runtime::spawn(async move {
                    let _ = models.select(&selected).await;
                });
            }

            if !started_at_login {
                present_main_window(app.handle());
            } else if initial.hide_dock_when_closed && initial.menu_bar_icon {
                set_dock_icon(app.handle(), false);
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            show_main_window,
            main_window_ready,
            app_version,
            app_name,
            is_dev_build,
            reset_dev_install,
            open_url,
            get_settings,
            update_settings,
            set_available_microphones,
            get_stats,
            get_activity,
            get_history,
            meeting_recorder_status,
            list_meetings,
            get_meeting,
            start_meeting,
            stop_meeting,
            cancel_meeting,
            rename_meeting,
            rename_meeting_speaker,
            summarize_meeting,
            set_meeting_memo,
            ask_meeting,
            finish_meeting,
            tag_meeting_speakers,
            delete_meeting,
            get_meeting_audio,
            export_meeting_audio,
            import_meeting_audio,
            install_diarizer,
            show_meetings,
            toggle_meeting_panel,
            show_meeting_panel,
            meeting_panel_target,
            begin_meeting_pill_drag,
            drag_meeting_pill,
            end_meeting_pill_drag,
            probe_system_audio,
            overlay_notice_done,
            cancel_diarizer_install,
            remove_diarizer,
            get_dictionary,
            add_dictionary_term,
            update_dictionary_term,
            remove_dictionary_term,
            import_dictionary,
            decline_dictionary_suggestion,
            delete_dictation,
            clear_history,
            get_dictation_audio,
            save_dictation_audio,
            save_dictation,
            update_dictation,
            get_model_state,
            start_model,
            select_model,
            transcribe,
            request_microphone,
            start_native_capture,
            stop_native_capture,
            toggle_dictation,
            model_catalog,
            download_model,
            delete_model,
            cancel_model_download,
            get_logs,
            clear_logs,
            append_log,
            check_for_update,
            install_update,
            update_available,
            start_overlay_dictation,
            accept_dictation,
            polish_dictation,
            cancel_dictation,
            retry_dictation,
            dismiss_dictation_retry,
            preview_indicator,
            report_dictation_state,
            report_dictation_clip,
            report_dictation_phrase,
            report_dictation_pause,
            get_hotkey_status,
            request_hotkey_permission,
            open_privacy_settings,
            get_ai_status,
            polish_model_catalog,
            download_polish_model,
            delete_polish_model,
            cancel_polish_model_download,
            set_openrouter_key,
            clear_openrouter_key,
            polish_selection,
            set_overlay_hit_region,
            begin_overlay_drag,
            drag_overlay,
            end_overlay_drag,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Waveform")
        .run(|app, event| match event {
            // Clicking the Dock icon of a running app with no open window.
            // Without this the icon appears inert.
            //
            // The HUD is an ordinary NSWindow -- tao's `focusable(false)` only
            // stops it becoming key, it does not stop a click activating the
            // application -- and AppKit reports that activation as a reopen
            // too. Pressing cancel or accept therefore raised the main window,
            // which is both wrong on its own terms and takes focus from the app
            // being dictated into. A reopen while the pointer is on the HUD came
            // from the HUD, not from the Dock, and is not a request for a window.
            //
            // "On the HUD" is the last moment the pointer was seen there, not
            // whether it is there now: dismissing a notice hides the HUD at
            // once, and the hidden HUD stops counting as hovered before the
            // reopen from that same click arrives.
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => {
                let hovered_at = app
                    .state::<AppState>()
                    .overlay_hovered_at
                    .load(Ordering::Relaxed);
                if unix_millis().saturating_sub(hovered_at) > OVERLAY_REOPEN_GRACE_MS {
                    present_main_window(app);
                }
            }
            // The engine is a separate process of several hundred megabytes and
            // does not exit on its own, so it has to be shut down explicitly or
            // it outlives the app.
            //
            // Bounded, because this runs on the AppKit thread: waiting here is
            // waiting with the window still on screen, which is a quit that
            // looks like a freeze. stop() signals the child before it awaits
            // anything, so giving up on the wait still leaves it dying.
            // Quitting mid-meeting keeps the meeting: the recording is
            // stopped and saved first, then the quit goes ahead. Nothing is
            // ever marked interrupted by a deliberate quit.
            RunEvent::ExitRequested { api, .. } => {
                let state = app.state::<AppState>();
                state.dictation.stop_typing();
                if state.quitting_after_stop.swap(true, Ordering::SeqCst) {
                    return;
                }
                let recorder = state.recorder.clone();
                if tauri::async_runtime::block_on(recorder.is_recording()) {
                    api.prevent_exit();
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = recorder.stop().await;
                        handle.exit(0);
                    });
                }
            }
            //
            // The wait is on a channel rather than a timer on the runtime, for
            // the reason `release_models` gives: a runtime timer is not
            // guaranteed to fire while this thread is blocked.
            RunEvent::Exit => {
                let state = app.state::<AppState>();
                state.dictation.stop_typing();
                release_models(&state);
                let models = state.models.clone();
                let (stopped, wait) = std::sync::mpsc::channel();
                tauri::async_runtime::spawn(async move {
                    models.stop().await;
                    let _ = stopped.send(());
                });
                let _ = wait.recv_timeout(std::time::Duration::from_millis(1500));
                // Last, once the engine has had its chance to stop: a pending
                // update is applied on any quit or restart, not only "Restart
                // to Update", and the bundle is not swapped under a running
                // engine. Nothing types after stop_typing above, so this
                // cannot reopen the stray-paste window around quit.
                updates::install_pending_on_exit();
            }
            _ => {}
        });
}

/// Builds the application menu.
///
/// Without one the standard editing shortcuts do not exist, so ⌘C and ⌘V do
/// nothing in a text field -- which matters most in the one field where typing
/// by hand is least likely, the API key.
fn build_app_menu(app: &tauri::AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let name = app_display_name();
    let about = AboutMetadata {
        name: Some(name.clone()),
        version: Some(env!("CARGO_PKG_VERSION").into()),
        comments: Some("Private, on-device voice transcription.".into()),
        ..Default::default()
    };

    let settings = MenuItem::with_id(app, "settings", "Settings…", true, Some("CmdOrCtrl+,"))?;
    let dictate = MenuItem::with_id(
        app,
        "toggle-dictation",
        "Start or Stop Listening",
        true,
        Some("CmdOrCtrl+D"),
    )?;
    let polish = MenuItem::with_id(app, "polish", "Polish Selection", true, None::<&str>)?;
    let about_title = format!("About {name}");

    let app_menu = Submenu::with_items(
        app,
        &name,
        true,
        &[
            &PredefinedMenuItem::about(app, Some(&about_title), Some(about))?,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;

    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;

    let dictation_menu =
        Submenu::with_items(app, "Dictation", true, &[&dictate, &polish])?;

    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;

    Menu::with_items(
        app,
        &[&app_menu, &edit_menu, &dictation_menu, &window_menu],
    )
}

/// Runs a menu action, from either the app menu or the menu bar icon.
fn handle_menu_action(app: &tauri::AppHandle, id: &str) {
    if id == "install-update" {
        install_update_from_menu(app);
        return;
    }
    if id == "microphone-default" {
        select_microphone_from_menu(app, String::new(), String::new());
        return;
    }
    if let Some(definition) = id
        .strip_prefix("model-")
        .and_then(|value| value.parse::<usize>().ok())
        .and_then(|index| MODELS.get(index))
    {
        select_model_from_menu(app, definition.id);
        return;
    }
    if let Some(index) = id
        .strip_prefix("microphone-device-")
        .and_then(|value| value.parse::<usize>().ok())
    {
        let device = app
            .state::<AppState>()
            .microphones
            .lock()
            .ok()
            .and_then(|devices| devices.get(index).cloned());
        if let Some(device) = device {
            select_microphone_from_menu(app, device.id, device.label);
        }
        return;
    }
    match id {
        "open" => present_main_window(app),
        "settings" => {
            present_main_window_on(app, "open-settings", serde_json::Value::Null);
        }
        "microphone-settings" => {
            present_main_window_on(app, "open-microphone-settings", serde_json::Value::Null);
        }
        "model-settings" => {
            present_main_window_on(app, "open-model-settings", serde_json::Value::Null);
        }
        "toggle-dictation" => {
            let dictation = app.state::<AppState>().dictation.clone();
            tauri::async_runtime::spawn(async move { dictation.toggle_from_app().await });
        }
        "shortcut-settings" => {
            present_main_window_on(app, "open-shortcut-settings", serde_json::Value::Null);
        }
        "paste-last" => {
            let dictation = app.state::<AppState>().dictation.clone();
            tauri::async_runtime::spawn(async move { dictation.paste_last().await });
        }
        "meeting-record" => {
            let state = app.state::<AppState>();
            let (settings, recorder, dictation) =
                (state.settings.clone(), state.recorder.clone(), state.dictation.clone());
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                // The first recording goes through the window, whose sheet
                // asks macOS for the other side of the call before it starts.
                // After that, recording starts where the user is: the pill
                // says it is on, and the window stays out of the way.
                if !settings.lock().await.value().meetings_intro_seen {
                    present_main_window_on(&app, "open-meetings", "record".into());
                    return;
                }
                if let Err(error) = recorder.start("").await {
                    dictation
                        .notice(Notice {
                            text: format!("Could not start recording: {error}"),
                            duration_ms: 6_000,
                            action: None,
                        })
                        .await;
                }
            });
        }
        "meeting-stop" => {
            let recorder = app.state::<AppState>().recorder.clone();
            tauri::async_runtime::spawn(async move {
                let _ = recorder.stop().await;
            });
        }
        "meeting-show" => {
            present_main_window_on(app, "open-meetings", "show".into());
        }
        "polish" => {
            let dictation = app.state::<AppState>().dictation.clone();
            tauri::async_runtime::spawn(async move { dictation.polish_selection().await });
        }
        "quit" => {
            app.state::<AppState>().dictation.stop_typing();
            app.exit(0);
        }
        _ => {}
    }
}

/// Switching model from the menu bar, which is `select_model` without a
/// window: persist the choice, tell every WebView, then load the engine.
///
/// The load is what takes time, and it is left until last so the menu's tick
/// has already moved by the time it starts. A failure is reported the way
/// every other model failure is, through `model-event`.
fn select_model_from_menu(app: &tauri::AppHandle, model_id: &'static str) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let (next, models) = {
            let state = app.state::<AppState>();
            let mut settings = state.settings.lock().await;
            let mut value = settings.value();
            if value.model_id == model_id {
                return;
            }
            value.model_id = model_id.to_string();
            (settings.update(value), state.models.clone())
        };
        let _ = app.emit("settings-changed", &next);
        if next.menu_bar_icon {
            refresh_tray_menu(&app);
        }
        let _ = models.select(model_id).await;
    });
}

/// Menu selections are settings changes too, so every WebView gets the same
/// event and the next dictation session uses the chosen input.
fn select_microphone_from_menu(app: &tauri::AppHandle, device_id: String, device_name: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let next = {
            let state = app.state::<AppState>();
            let mut settings = state.settings.lock().await;
            let mut next = settings.value();
            next.microphone_device_id = device_id;
            next.microphone_device_name = device_name;
            settings.update(next)
        };
        let _ = app.emit("settings-changed", &next);
        if next.menu_bar_icon {
            refresh_tray_menu(&app);
        }
    });
}

/// One line of a dictation, for a menu that has one line to give it.
///
/// Line breaks become spaces before anything is measured: a menu item draws a
/// single line whatever it is handed, so a newline would only make the width
/// unpredictable. The cut is by character rather than by byte, because a
/// dictation is text and slicing UTF-8 mid-character panics.
fn menu_preview(text: &str) -> String {
    const MAX_CHARS: usize = 44;
    let flattened = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flattened.chars().count() <= MAX_CHARS {
        return flattened;
    }
    let kept: String = flattened.chars().take(MAX_CHARS).collect();
    format!("{}…", kept.trim_end())
}

/// Writes an accelerator the way a menu does, so the menu bar reads like one.
fn accelerator_label(accelerator: &str) -> String {
    if accelerator == "none" {
        return "Off".into();
    }
    accelerator
        .replace("CommandOrControl+", "⌘")
        .replace("Command+", "⌘")
        .replace("Control+", "⌃")
        .replace("Alt+", "⌥")
        .replace("Shift+", "⇧")
}

/// The model picker for the menu bar.
///
/// The whole catalogue, under the same headings the models page uses, so the
/// two places a model is chosen do not present different lists. A model that
/// would need a download or a terminal is listed and disabled: the menu bar
/// can switch between models that are here, and the window is where models
/// arrive.
fn build_model_menu(
    app: &tauri::AppHandle,
    selected: &str,
    state: &AppState,
) -> tauri::Result<Submenu<tauri::Wry>> {
    // "Speech", because polish has a model too and this is not it.
    let menu = Submenu::new(app, "Speech Model", true)?;
    let mut heading: Option<&str> = None;
    for (index, definition) in MODELS.iter().enumerate() {
        let group = definition.group.heading();
        // Separators rather than nested submenus: the point of this menu is to
        // switch models in one gesture, and a submenu per group adds a hop to
        // every one of them.
        if heading.is_some_and(|previous| previous != group) {
            menu.append(&PredefinedMenuItem::separator(app)?)?;
        }
        heading = Some(group);
        let item = CheckMenuItem::with_id(
            app,
            format!("model-{index}"),
            definition.short_label,
            state.models.is_ready(definition) || definition.id == selected,
            definition.id == selected,
            None::<&str>,
        )?;
        menu.append(&item)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        "model-settings",
        "Model settings…",
        true,
        None::<&str>,
    )?)?;
    Ok(menu)
}

/// Builds menu contents independently of the persistent menu bar icon.
/// The meeting being recorded, if the recorder can say so without waiting.
fn state_recording(app: &tauri::AppHandle) -> Option<Meeting> {
    let recorder = app.state::<AppState>().recorder.clone();
    tauri::async_runtime::block_on(async {
        tokio::time::timeout(std::time::Duration::from_millis(200), recorder.recording())
            .await
            .ok()
            .flatten()
    })
}

fn build_tray_menu(app: &tauri::AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let name = app_display_name();
    let open = MenuItem::with_id(app, "open", format!("Open {name}"), true, None::<&str>)?;
    // The same id as the app menu's Settings…, so the one handler serves both.
    let settings_item = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let polish = MenuItem::with_id(app, "polish", "Polish selection", true, None::<&str>)?;
    // A live microphone is never a surprise: while a meeting records, the
    // first thing in the menu says so and stops it.
    let recording = state_recording(app);
    let meeting_item = match &recording {
        Some(meeting) => MenuItem::with_id(
            app,
            "meeting-stop",
            format!("Stop recording “{}”", menu_preview(&meeting.title)),
            true,
            None::<&str>,
        )?,
        None => MenuItem::with_id(app, "meeting-record", "Record a meeting", true, None::<&str>)?,
    };
    let meeting_show = recording
        .as_ref()
        .map(|_| MenuItem::with_id(app, "meeting-show", "Show meeting", true, None::<&str>))
        .transpose()?;
    let quit = MenuItem::with_id(app, "quit", format!("Quit {name}"), true, None::<&str>)?;
    let microphone_menu = Submenu::new(app, "Microphone", true)?;
    let state = app.state::<AppState>();
    let settings = state
        .settings
        .try_lock()
        .map(|settings| settings.value())
        .unwrap_or_default();

    // Naming the keys here is the point: the menu bar is where someone looks
    // when they have forgotten them, and it is reachable without the window.
    let shortcut_menu = Submenu::new(app, "Shortcuts", true)?;
    let dictate_key = hotkey::label_for(&settings.hotkey_id).unwrap_or("Off");
    shortcut_menu.append(&MenuItem::with_id(
        app,
        "shortcut-dictate",
        format!("Dictate — {dictate_key}"),
        false,
        None::<&str>,
    )?)?;
    shortcut_menu.append(&MenuItem::with_id(
        app,
        "shortcut-polish",
        format!("Polish selection — {}", accelerator_label(&settings.polish_shortcut)),
        false,
        None::<&str>,
    )?)?;
    shortcut_menu.append(&PredefinedMenuItem::separator(app)?)?;
    shortcut_menu.append(&MenuItem::with_id(
        app,
        "shortcut-settings",
        "Change shortcuts…",
        true,
        None::<&str>,
    )?)?;

    // Disabled rather than hidden when there is nothing to paste, so the item
    // does not appear and disappear as history comes and goes.
    let last_dictation = state
        .history
        .try_lock()
        .ok()
        .and_then(|history| history.entries().ok())
        .and_then(|entries| entries.into_iter().find(SavedDictation::has_words))
        .map(|entry| entry.text);
    let paste_last = MenuItem::with_id(
        app,
        "paste-last",
        "Paste last transcription",
        last_dictation.is_some(),
        None::<&str>,
    )?;
    // What will be pasted, said once and quietly. A disabled item is how a menu
    // renders text that is there to be read rather than chosen.
    let paste_preview = last_dictation.as_deref().map(menu_preview);
    let paste_preview = paste_preview
        .map(|line| MenuItem::with_id(app, "paste-last-preview", line, false, None::<&str>))
        .transpose()?;
    let devices = state
        .microphones
        .lock()
        .map(|devices| devices.clone())
        .unwrap_or_default();
    // The renderer carries Waveform's automatic choice as the first entry.
    // Before the first capture there is no list yet, so the plain word stands in.
    // Empty-id Auto is stripped before it reaches the tray list, so the label
    // is rebuilt here to match Settings: capture prefers the built-in mic when
    // nothing is pinned, and falls back to macOS's default otherwise.
    let auto_label = if devices.is_empty()
        || devices
            .iter()
            .any(|device| mic::is_built_in_input(&device.label))
    {
        "Auto (built-in mic)".to_string()
    } else {
        "Auto-detect".to_string()
    };
    let system_default = CheckMenuItem::with_id(
        app,
        "microphone-default",
        auto_label,
        true,
        settings.microphone_device_id.is_empty(),
        None::<&str>,
    )?;
    microphone_menu.append(&system_default)?;
    for (index, device) in devices.iter().enumerate() {
        if device.id.is_empty() {
            continue;
        }
        let item = CheckMenuItem::with_id(
            app,
            format!("microphone-device-{index}"),
            &device.display_label,
            true,
            device.id == settings.microphone_device_id,
            None::<&str>,
        )?;
        microphone_menu.append(&item)?;
    }
    if !settings.microphone_device_id.is_empty()
        && !devices
            .iter()
            .any(|device| device.id == settings.microphone_device_id)
    {
        let name = if settings.microphone_device_name.is_empty() {
            "microphone"
        } else {
            &settings.microphone_device_name
        };
        let unavailable = CheckMenuItem::with_id(
            app,
            "microphone-unavailable",
            format!("Unavailable: {name}"),
            false,
            true,
            None::<&str>,
        )?;
        microphone_menu.append(&unavailable)?;
    }
    let microphone_settings = MenuItem::with_id(
        app,
        "microphone-settings",
        "Microphone settings…",
        true,
        None::<&str>,
    )?;
    let model_menu = build_model_menu(app, &settings.model_id, &state)?;
    microphone_menu.append(&PredefinedMenuItem::separator(app)?)?;
    microphone_menu.append(&microphone_settings)?;
    // Assembled rather than declared, because the preview line is only there
    // when there is a dictation for it to preview.
    let separator = PredefinedMenuItem::separator(app)?;
    // First, and only once one is downloaded: the menu bar is where a menu
    // bar app is looked at, so an update waiting is said here, not only in a
    // window that may never be opened.
    let update = updates::available()
        .map(|version| {
            MenuItem::with_id(
                app,
                "install-update",
                format!("Restart to Update to {version}"),
                true,
                None::<&str>,
            )
        })
        .transpose()?;
    let mut items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = Vec::new();
    if let Some(update) = update.as_ref() {
        items.push(update);
        items.push(&separator);
    }
    // Meetings is a Labs feature: its items appear once it is switched on,
    // and whenever a recording is live, which is never something to hide.
    if settings.meetings_enabled || recording.is_some() {
        items.push(&meeting_item);
    }
    if let Some(show) = meeting_show.as_ref() {
        items.push(show);
    }
    items.push(&separator);
    items.extend([
        &open as &dyn tauri::menu::IsMenuItem<tauri::Wry>,
        &settings_item,
        &separator,
    ]);
    // The items that type into another app sit well away from Quit, with the
    // submenus between: a click that slips off Quit should open a submenu,
    // not paste or rewrite text in whatever app is in front.
    items.push(&paste_last);
    if let Some(preview) = paste_preview.as_ref() {
        items.push(preview);
    }
    items.extend([
        &polish as &dyn tauri::menu::IsMenuItem<tauri::Wry>,
        &separator,
        &model_menu,
        &microphone_menu,
        &shortcut_menu,
        &separator,
        &quit,
    ]);
    Menu::with_items(app, &items)
}

/// Creates the menu bar icon when first shown.
fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let menu = build_tray_menu(app)?;
    let icon = tray_icon()?;

    TrayIconBuilder::with_id("waveform")
        .icon(icon)
        // A template image is recoloured by macOS to match the menu bar, in
        // light and dark and when the bar is highlighted.
        .icon_as_template(true)
        .menu(&menu)
        // Either button opens the menu. A left click that launched the window
        // instead made the icon behave unlike every other menu bar item, and
        // left no way to reach Quit without knowing to right click.
        .show_menu_on_left_click(true)
        // No `on_menu_event` here: the app-wide handler in `run` already
        // receives tray menu events, and a second one ran every item twice --
        // "Record a meeting" started a recording, then failed to start another.
        .build(app)?;
    if let Some(tray) = app.tray_by_id("waveform") {
        size_tray_icon(&tray);
    }
    Ok(())
}

/// How tall the menu bar icon is drawn, in points. tray-icon 0.24 drew every
/// icon 18pt tall; 0.27 draws it at its pixel size, only shrinking it to fit
/// the 22pt bar, so the 44px artwork came out larger than the system's own.
const TRAY_ICON_HEIGHT: f64 = 18.0;

/// Draws the icon just set at [`TRAY_ICON_HEIGHT`], keeping its pixels, so it
/// stays sharp on a Retina screen. Called after every icon change, which
/// replaces the image with one at the library's size.
fn size_tray_icon(tray: &tauri::tray::TrayIcon) {
    #[cfg(not(target_os = "macos"))]
    let _ = tray;
    #[cfg(target_os = "macos")]
    let _ = tray.with_inner_tray_icon(|inner| {
        use objc2::encode::{Encode, Encoding};
        use objc2::msg_send;
        use objc2::runtime::AnyObject;

        #[repr(C)]
        struct Size {
            width: f64,
            height: f64,
        }
        unsafe impl Encode for Size {
            const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
        }

        let Some(item) = inner.ns_status_item() else { return };
        unsafe {
            let item = objc2::rc::Retained::as_ptr(&item) as *mut AnyObject;
            let button: *mut AnyObject = msg_send![item, button];
            if button.is_null() {
                return;
            }
            // Held here, so the image outlives the button letting go of it below.
            let image: *mut AnyObject = msg_send![button, image];
            let Some(image) = objc2::rc::Retained::retain(image) else { return };
            let size: Size = msg_send![&*image, size];
            if size.height <= 0.0 {
                return;
            }
            let width = size.width * TRAY_ICON_HEIGHT / size.height;
            let _: () = msg_send![&*image, setSize: Size { width, height: TRAY_ICON_HEIGHT }];
            // Set again so the button lays out for the new size.
            let none: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![button, setImage: none];
            let _: () = msg_send![button, setImage: &*image];
        }
    });
}

/// The menu bar icon, with a small dot when a downloaded update is waiting.
///
/// The dot is part of the template image, so macOS draws it in the same ink
/// as the bars: news, the way other menu bar apps show it, not an alarm.
fn tray_icon() -> tauri::Result<tauri::image::Image<'static>> {
    // Windows draws tray icons as they are, with no template recolouring, so
    // the black bars would vanish on a dark taskbar. The app icon reads on both.
    #[cfg(windows)]
    let bytes: &'static [u8] = include_bytes!("../../icons/tray-icon-windows.png");
    #[cfg(not(windows))]
    let bytes: &'static [u8] = if updates::available().is_some() {
        include_bytes!("../../icons/tray-icon-update.png")
    } else {
        include_bytes!("../../icons/tray-icon.png")
    };
    tauri::image::Image::from_bytes(bytes)
}

/// WebView commands run off the AppKit thread. Tray mutation must return to it
/// or macOS aborts with a BoardServices threading violation.
pub(crate) fn refresh_tray_menu(app: &tauri::AppHandle) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        // Recreating the status item makes macOS remove and reinsert it,
        // shifting menu bar icons whenever dictation discovers microphones.
        if let Some(tray) = app.tray_by_id("waveform") {
            if let Ok(menu) = build_tray_menu(&app) {
                let _ = tray.set_menu(Some(menu));
            }
            if let Ok(icon) = tray_icon() {
                let _ = tray.set_icon(Some(icon));
                let _ = tray.set_icon_as_template(true);
                size_tray_icon(&tray);
            }
        }
    });
}

/// WebView commands run off the AppKit thread. Creating and removing a menu
/// bar icon must both return to it or macOS terminates the process.
fn set_tray_visibility(app: &tauri::AppHandle, visible: bool) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        if visible {
            if app.tray_by_id("waveform").is_none() {
                let _ = build_tray(&app);
            }
        } else {
            app.remove_tray_by_id("waveform");
        }
    });
}

fn set_launch_at_login(app: &tauri::AppHandle, enabled: bool) {
    let manager = app.autolaunch();
    let _ = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
}

/// How often the cursor is sampled while the HUD is on screen. Fast enough
/// that the pill reacts as a hover should, slow enough to be free.
const OVERLAY_HOVER_POLL_MS: u64 = 60;

/// How long after the pointer was last on the HUD a reopen is still taken to
/// have come from it. Several poll ticks, and far less than the trip to the Dock.
const OVERLAY_REOPEN_GRACE_MS: u64 = 500;

fn unix_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// Where the pointer is over the HUD, in the webview's own coordinates.
#[derive(Clone, Copy, Serialize)]
struct OverlayCursor {
    x: f64,
    y: f64,
}

/**
 * Reports where the pointer is over the HUD, because the HUD cannot see it.
 *
 * WebKit raises `mouseenter` and matches `:hover` from an `NSTrackingArea`
 * that only fires for the key window, or at most the active application. The
 * HUD is neither by construction: it is built non-focusable so it can never
 * steal focus from the app being dictated into, and it is on screen precisely
 * when some other app is frontmost. So no pointer event ever arrives and no
 * `:hover` rule ever matches -- the pill only expanded once a click had been
 * delivered, because clicks do reach the window under the cursor whatever app
 * owns it, and WebKit then synthesises the enter it never sent.
 *
 * A position rather than a yes/no, so the HUD can work out which control the
 * pointer is over and light it up. Emitted only when it changes.
 */
fn watch_overlay_hover(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last: Option<(i32, i32)> = None;
        // The window is born clickable, which is what a fresh HUD needs.
        let mut clickable = true;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(OVERLAY_HOVER_POLL_MS)).await;

            let Some(overlay) = app.get_webview_window(OVERLAY_LABEL) else {
                continue;
            };

            // A hidden HUD cannot be hovered, and asking a hidden window for
            // its bounds is wasted work on every tick it stays hidden.
            let visible = matches!(overlay.is_visible(), Ok(true));
            let next = if visible {
                match (
                    app.cursor_position(),
                    overlay.outer_position(),
                    overlay.outer_size(),
                    overlay.scale_factor(),
                ) {
                    (Ok(cursor), Ok(origin), Ok(size), Ok(scale)) => {
                        let x = cursor.x - origin.x as f64;
                        let y = cursor.y - origin.y as f64;
                        let inside = x >= 0.0
                            && y >= 0.0
                            && x < size.width as f64
                            && y < size.height as f64;
                        inside.then(|| {
                            ((x / scale).round() as i32, (y / scale).round() as i32)
                        })
                    }
                    _ => continue,
                }
            } else {
                None
            };

            // The window is far bigger than the pill, to hold the tooltips,
            // and a transparent window still swallows clicks. Anything outside
            // the pill is handed back to whatever is underneath.
            let over_pill = next.is_some_and(|(x, y)| {
                match app
                    .state::<AppState>()
                    .overlay_hit_region
                    .lock()
                    .ok()
                    .and_then(|region| *region)
                {
                    Some((rx, ry, rw, rh)) => {
                        let (x, y) = (f64::from(x), f64::from(y));
                        x >= rx && y >= ry && x < rx + rw && y < ry + rh
                    }
                    // Nothing measured yet. Stay clickable rather than let
                    // clicks fall through a HUD that is really there.
                    None => true,
                }
            });
            if over_pill != clickable {
                clickable = over_pill;
                let _ = overlay.set_ignore_cursor_events(!over_pill);
            }

            // Quiet while the pointer is away, but every tick while it is
            // near: the HUD decides what counts as "on the pill" by measuring
            // itself, and the pill changes size under a cursor that never
            // moved. Reporting only on change would leave it collapsed under a
            // pointer sitting right on it.
            if next.is_none() && last.is_none() {
                continue;
            }
            last = next;
            if next.is_some() {
                app.state::<AppState>()
                    .overlay_hovered_at
                    .store(unix_millis(), Ordering::Relaxed);
            }
            let _ = overlay.emit_to(
                OVERLAY_LABEL,
                "overlay-cursor",
                next.map(|(x, y)| OverlayCursor {
                    x: x as f64,
                    y: y as f64,
                }),
            );
        }
    });
}

/// Builds the dictation HUD: frameless, transparent, and never focusable.
fn build_overlay_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(
        app,
        OVERLAY_LABEL,
        WebviewUrl::App("overlay.html".into()),
    )
    .title(format!("{} listening", app_display_name()))
    .inner_size(OVERLAY_WIDTH, OVERLAY_HEIGHT)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(false)
    .always_on_top(true)
    .visible_on_all_workspaces(true)
    .skip_taskbar(true)
    // Load-bearing: a focusable HUD would steal focus from the app being
    // dictated into, and the synthetic paste would land in Waveform. See
    // `panel::make_non_activating`, which closes the other half of this.
    .focusable(false)
    .focused(false)
    // A click on an inactive window is normally spent bringing that window
    // forward. The HUD is never coming forward, so without this its buttons
    // would need pressing twice.
    .accept_first_mouse(true)
    .visible(false)
    .build()?;

    // Load-bearing, not a nicety: without it, clicking cancel or accept brings
    // Waveform forward and the paste that follows lands in the wrong app.
    if let Some(overlay) = app.get_webview_window(OVERLAY_LABEL) {
        if let Err(reason) = panel::make_non_activating(&overlay) {
            eprintln!("HUD stayed an ordinary window, so clicking it will focus Waveform: {reason}");
        }
    }
    Ok(())
}

/// Overlays the changed fields of `patch` onto `current`.
fn merge_settings(
    current: &AppSettings,
    patch: &serde_json::Value,
) -> Result<AppSettings, String> {
    let mut merged =
        serde_json::to_value(current).map_err(|error| format!("Invalid settings: {error}"))?;

    if let (Some(base), Some(fields)) = (merged.as_object_mut(), patch.as_object()) {
        for (key, value) in fields {
            base.insert(key.clone(), value.clone());
        }
    }

    serde_json::from_value(merged).map_err(|error| format!("Invalid settings patch: {error}"))
}

/// The directory both hosts keep their settings, stats and model runtime in.
///
/// Tauri's `app_config_dir` would resolve to the bundle identifier, but the
/// Electron build uses the app *name*, and the Qwen runtime installer writes
/// there too. Matching that path is what actually lets one configuration and
/// one downloaded runtime serve either host.
fn user_data_dir(app: &tauri::AppHandle) -> PathBuf {
    if cfg!(target_os = "macos") {
        if let Some(home) = crate::paths::waveform_home() {
            return home;
        }
    }
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
}

/// Locates the repo when running unbundled; scripts/ lives beside it.
///
/// `CARGO_MANIFEST_DIR` is resolved by the compiler, so the fallback bakes the
/// build machine's absolute path -- and the builder's username with it -- into
/// the binary as a plain string. `--remap-path-prefix` does not reach an
/// `env!`, so a published build compiles without that arm: an installed .app
/// reads its scripts from the bundle's resources and has no checkout to find.
/// `WAVEFORM_PROJECT_ROOT` still points a dist build at one when asked.
#[cfg(feature = "dist")]
fn project_root() -> PathBuf {
    std::env::var("WAVEFORM_PROJECT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

/// Locates the repo when running unbundled; scripts/ lives beside it.
#[cfg(not(feature = "dist"))]
fn project_root() -> PathBuf {
    std::env::var("WAVEFORM_PROJECT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."))
        })
}

use std::path::Path;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meeting_panel_takes_the_right_quarter() {
        // A 1440x900 display at 2x, with a 25-point menu bar.
        assert_eq!(meeting_panel_frame(0, 50, 2880, 1750, 640), (2160, 50, 720, 1750));
        // A second display to the left of the first.
        assert_eq!(meeting_panel_frame(-1920, 0, 1920, 1080, 320), (-480, 0, 480, 1080));
    }

    #[test]
    fn meeting_panel_keeps_a_readable_width() {
        assert_eq!(meeting_panel_frame(0, 0, 1024, 768, 320), (704, 0, 320, 768));
        assert_eq!(meeting_panel_frame(0, 0, 200, 768, 320), (0, 0, 200, 768));
    }

    #[test]
    fn saved_audio_names_cannot_leave_downloads() {
        assert_eq!(export_file_stem("../../etc/passwd"), "etcpasswd");
        assert_eq!(export_file_stem("Waveform 2026-09-25 at 13.12.04.wav"), "Waveform 2026-09-25 at 13.12.04");
        assert_eq!(export_file_stem("  .hidden"), "hidden");
        assert_eq!(export_file_stem("///"), "Waveform dictation");
    }

    #[test]
    fn saved_audio_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("waveform-save-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let first = unused_path(&dir, "clip");
        assert_eq!(first, dir.join("clip.wav"));
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(unused_path(&dir, "clip"), dir.join("clip 2.wav"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn customised() -> AppSettings {
        AppSettings {
            model_id: "qwen3-asr-0.6b".into(),
            hotkey_id: "right-option".into(),
            hold_ms: 200,
            theme: "light".into(),
            ..AppSettings::default()
        }
    }

    #[test]
    fn reads_a_display_name_from_the_plist() {
        let body = "\
            <key>CFBundleIdentifier</key><string>com.webtiara.waveform.dev</string>\n\
            <key>CFBundleDisplayName</key><string>Waveform Dev</string>\n";
        assert_eq!(
            plist_string(body, "CFBundleDisplayName").as_deref(),
            Some("Waveform Dev")
        );
        assert_eq!(
            plist_string(body, "CFBundleIdentifier").as_deref(),
            Some("com.webtiara.waveform.dev")
        );
        assert_eq!(plist_string(body, "CFBundleName"), None);
    }

    #[test]
    fn a_short_dictation_previews_whole() {
        assert_eq!(menu_preview("Hello there"), "Hello there");
    }

    #[test]
    fn a_preview_is_one_line() {
        assert_eq!(menu_preview("first line\nsecond  line"), "first line second line");
    }

    #[test]
    fn a_long_dictation_is_cut_and_marked() {
        let preview = menu_preview(&"word ".repeat(40));
        assert!(preview.ends_with('…'), "{preview}");
        assert!(preview.chars().count() <= 45, "{preview}");
    }

    /// Cutting by byte would split a multi-byte character and panic; a
    /// dictation is text, so this is the ordinary case rather than a corner.
    #[test]
    fn a_preview_cuts_between_characters() {
        assert_eq!(menu_preview(&"é".repeat(10)), "é".repeat(10));
        let preview = menu_preview(&"é".repeat(80));
        assert!(preview.ends_with('…'));
        assert!(preview.chars().count() <= 45);
    }

    /// The interface sends only what changed. Every other choice must survive.
    #[test]
    fn a_partial_patch_leaves_other_settings_alone() {
        let current = customised();
        let patch = serde_json::json!({ "theme": "dark" });
        let merged = merge_settings(&current, &patch).expect("merges");

        assert_eq!(merged.theme, "dark");
        assert_eq!(merged.model_id, "qwen3-asr-0.6b");
        assert_eq!(merged.hotkey_id, "right-option");
        assert_eq!(merged.hold_ms, 200);
    }

    #[test]
    fn an_empty_patch_changes_nothing() {
        let current = customised();
        let merged = merge_settings(&current, &serde_json::json!({})).expect("merges");
        assert_eq!(merged.model_id, current.model_id);
        assert_eq!(merged.hotkey_id, current.hotkey_id);
        assert_eq!(merged.theme, current.theme);
    }

    #[test]
    fn a_patch_can_clear_the_overlay_position() {
        let mut current = customised();
        current.overlay_x = Some(10);
        current.overlay_y = Some(20);

        let patch = serde_json::json!({ "overlayX": null, "overlayY": null });
        let merged = merge_settings(&current, &patch).expect("merges");
        assert!(merged.overlay_x.is_none());
        assert!(merged.overlay_y.is_none());
    }

    #[test]
    fn patching_several_fields_at_once_keeps_all_of_them() {
        let current = customised();
        let patch = serde_json::json!({
            "polishLevel": "light",
            "polishShortcut": "Alt+2",
        });
        let merged = merge_settings(&current, &patch).expect("merges");
        assert_eq!(merged.polish_level, "light");
        assert_eq!(merged.polish_shortcut, "Alt+2");
        assert_eq!(merged.hotkey_id, "right-option");
    }

    #[test]
    fn only_web_addresses_are_opened() {
        assert!(is_web_url("https://vipinyadav.com"));
        assert!(is_web_url("http://example.com"));
        assert!(!is_web_url("file:///etc/passwd"));
        assert!(!is_web_url("javascript:alert(1)"));
    }
}
