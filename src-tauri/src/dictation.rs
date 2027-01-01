//! Coordinates a dictation session across the helper, the overlay and the app.
//!
//! The overlay window owns the microphone; this decides when it should be
//! listening, what happens to each finished phrase, and how the interface is
//! told about it.

use crate::gestures::{Command, GestureMachine};
use crate::dictionary::{self, DictionaryStore};
use crate::history::{HistoryStore, NewDictation};
use crate::hotkey::{find_helper, key_code_for, HelperEvent, HotkeyHelper};
use crate::model_server::ModelServer;
use crate::rewrite::Rewriter;
use crate::settings::SettingsStore;
use crate::stats::StatsStore;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;
use std::time::Instant;
use tokio::time::{interval, Duration};

const OVERLAY_LABEL: &str = "overlay";
const MAIN_LABEL: &str = "main";
/// The gesture machine's tap window has to be polled; this is fine-grained
/// enough that a released tap is never perceptibly late.
const TICK: Duration = Duration::from_millis(50);
/// How long a tapped session waits for speech before giving up.
///
/// A tap ends when the speaker pauses, but a tap with nobody speaking has no
/// pause to wait for. The trigger key is one people also press for ordinary
/// shortcuts, so a stray tap must not leave the microphone open indefinitely.
/// The pill ends a tap nobody speaks into well before this; this is the
/// backstop for one it cannot end, such as a stream that never arrived.
const TAP_SESSION_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub supported: bool,
    pub running: bool,
    pub tap_active: bool,
    pub accessibility: bool,
    pub input_monitoring: bool,
    /// "granted", "denied", "restricted", "not-determined" or "unknown".
    pub microphone: String,
    pub binding: String,
    /// Whether the selected speech engine is installed on this machine.
    pub engine_installed: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DictationCommand {
    action: String,
    sink: String,
    mode: String,
    /// Why, for the actions where something went wrong. The pill has nowhere to
    /// put a sentence, but it hands this back to the window, which does.
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationStatus {
    pub state: String,
    #[serde(default = "default_sink")]
    pub sink: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Held audio can be transcribed again without speaking.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_retry: bool,
}

fn default_sink() -> String {
    "insert".into()
}
fn default_mode() -> String {
    "hold".into()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationPhrase {
    pub text: String,
    #[serde(default = "default_sink")]
    pub sink: String,
    /// How long the speaking took, first voiced frame to last. The overlay
    /// measures it; nothing sends it back the other way.
    #[serde(default, skip_serializing)]
    pub speech_ms: u64,
}

/// Phrase audio stashed before transcription finishes.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationClip {
    pub wav_bytes: Vec<u8>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DictationUpdate {
    status: DictationStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    phrase: Option<DictationPhrase>,
}

#[derive(Clone)]
struct Session {
    sink: String,
    mode: String,
    /// Set for a tapped session: it ends itself once the speaker pauses,
    /// rather than waiting to be stopped.
    stop_when_speech_ends: bool,
}

/// Something said beside the Wave Bar, where it is seen with the window closed.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub text: String,
    /// Milliseconds the notice stays; a bar drains over it.
    pub duration_ms: u64,
    pub action: Option<NoticeAction>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum NoticeAction {
    /// Removes the terms just learned.
    UndoDictionary { ids: Vec<i64> },
}

/// A term just learned from a correction, with enough to undo it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnedTerm {
    pub id: i64,
    pub text: String,
    pub heard_as: String,
}

/// The first few words, for a log line.
fn short(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().take(12).collect();
    let mut out = words.join(" ");
    if text.split_whitespace().count() > 12 {
        out.push('…');
    }
    out
}

pub struct Dictation {
    app: AppHandle,
    logs: Arc<crate::logs::Logs>,
    settings: Arc<Mutex<SettingsStore>>,
    stats: Arc<Mutex<StatsStore>>,
    history: Arc<Mutex<HistoryStore>>,
    dictionary: Arc<Mutex<DictionaryStore>>,
    rewriter: Arc<Rewriter>,
    models: Arc<ModelServer>,
    helper: Arc<HotkeyHelper>,
    gestures: Mutex<GestureMachine>,
    session: Mutex<Option<Session>>,
    status: Mutex<HotkeyStatus>,
    polishing: Mutex<bool>,
    /// Set when Escape arrives mid-polish. The request itself cannot be
    /// recalled, but its result must not be pasted after the user backed out.
    polish_cancelled: Mutex<bool>,
    /// The system Accessibility dialog is shown once per run at most; macOS
    /// only presents it the first time anyway, and repeating it is noise.
    accessibility_prompted: Mutex<bool>,
    /// Accelerators currently bound, so each can be released individually.
    /// Releasing all of them would drop Escape along with the polish key.
    polish_accelerator: Mutex<Option<String>>,
    escape_bound: Mutex<bool>,
    /// The key the helper is watching, used to reject stray events.
    watched_key: Mutex<Option<i64>>,
    /// Incremented per session, so a timeout only ends the session it was
    /// started for and never a later one.
    generation: Mutex<u64>,
    /// Phrases transcribed so far in this session, each with how long its
    /// speech took in milliseconds (zero when the overlay did not say).
    ///
    /// Held until the session ends rather than inserted as they arrive:
    /// text appearing mid-sentence interrupts the person still speaking, and
    /// pastes into whatever they may have clicked on in the meantime.
    pending: Mutex<Vec<(String, u64)>>,
    /// WAV clips stashed as soon as a phrase is cut, before transcription.
    ///
    /// Idle flush used to run against an empty buffer when the engine returned
    /// no words (or the phrase IPC lagged). Keeping audio here means history
    /// still gets a row the user can retry from.
    pending_audio: Mutex<Vec<Vec<u8>>>,
    /// The overlay is showing a failed attempt with Retry and still holds its
    /// clips. Only then does `pending_audio` belong to a finished session that
    /// a new one must save before clearing; otherwise it is a phrase still in
    /// flight from a quick re-press.
    retry_held: Mutex<bool>,
    /// The app that was frontmost when the session began, unless that was
    /// Waveform. Opening Waveform's window mid-dictation must not steal the
    /// paste; see `focus`.
    paste_target: Mutex<Option<i32>>,
    /// Where this session's text is going, kept because the last phrases
    /// arrive after the session itself has ended.
    pending_sink: Mutex<String>,
    /// Set by a cancel, so the buffered text is dropped rather than inserted.
    discard_pending: Mutex<bool>,
    /// Set by the indicator's polish button: rewrite this dictation even when
    /// the standing "clean up dictation" setting is off.
    rewrite_pending: Mutex<bool>,
}

impl Dictation {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        app: AppHandle,
        logs: Arc<crate::logs::Logs>,
        settings: Arc<Mutex<SettingsStore>>,
        stats: Arc<Mutex<StatsStore>>,
        history: Arc<Mutex<HistoryStore>>,
        dictionary: Arc<Mutex<DictionaryStore>>,
        rewriter: Arc<Rewriter>,
        models: Arc<ModelServer>,
    ) -> Arc<Self> {
        Arc::new(Self {
            app,
            logs,
            settings,
            stats,
            history,
            dictionary,
            rewriter,
            models,
            helper: HotkeyHelper::new(),
            gestures: Mutex::new(GestureMachine::new(300, 420)),
            session: Mutex::new(None),
            status: Mutex::new(HotkeyStatus {
                supported: cfg!(any(target_os = "macos", windows)),
                running: false,
                tap_active: false,
                accessibility: false,
                input_monitoring: false,
                microphone: "unknown".into(),
                binding: "none".into(),
                engine_installed: false,
            }),
            polishing: Mutex::new(false),
            polish_cancelled: Mutex::new(false),
            accessibility_prompted: Mutex::new(false),
            polish_accelerator: Mutex::new(None),
            escape_bound: Mutex::new(false),
            watched_key: Mutex::new(None),
            generation: Mutex::new(0),
            pending: Mutex::new(Vec::new()),
            pending_audio: Mutex::new(Vec::new()),
            retry_held: Mutex::new(false),
            paste_target: Mutex::new(None),
            pending_sink: Mutex::new("insert".into()),
            discard_pending: Mutex::new(false),
            rewrite_pending: Mutex::new(false),
        })
    }

    pub async fn status(&self) -> HotkeyStatus {
        self.snapshot().await
    }

    /// The stored status with the live fields filled in.
    ///
    /// Engine installation is checked rather than remembered, because it can
    /// change while the app is open. Every path that reports status goes
    /// through here; emitting the stored value directly would push a stale
    /// `engine_installed` over a correct one.
    async fn snapshot(&self) -> HotkeyStatus {
        let mut status = self.status.lock().await.clone();
        status.engine_installed = self.models.is_installed().await;
        status
    }

    pub async fn initialize(self: &Arc<Self>, project_root: PathBuf) {
        let resource_dir = self.app.path().resource_dir().ok();
        let Some(binary) = find_helper(resource_dir.as_deref(), &project_root) else {
            self.patch_status(|status| status.supported = false).await;
            return;
        };

        // Key events go through one queue, in order, timed as they arrive.
        // Spawned one task each, a down and its up could be handled in either
        // order, and timed when they ran rather than when they happened: a
        // held key read as a tap, or an up landed before its down and left a
        // session running with nothing to end it.
        let (keys, mut queued) = tokio::sync::mpsc::unbounded_channel::<(String, i64, Instant)>();
        let key_handler = self.clone();
        tauri::async_runtime::spawn(async move {
            while let Some((phase, key_code, at)) = queued.recv().await {
                key_handler.handle_key(&phase, key_code, at).await;
            }
        });

        let listener = self.clone();
        if self
            .helper
            .start(binary, move |event| {
                if let HelperEvent::Key { phase, key_code } = event {
                    let _ = keys.send((phase, key_code, Instant::now()));
                    return;
                }
                let handler = listener.clone();
                tauri::async_runtime::spawn(async move {
                    handler.handle_helper_event(event).await;
                });
            })
            .await
            .is_err()
        {
            self.patch_status(|status| status.supported = false).await;
            return;
        }

        self.patch_status(|status| status.running = true).await;
        self.apply_settings().await;
        self.spawn_tick_loop();
    }

    /// Re-reads timings and the binding after settings change.
    pub async fn apply_settings(self: &Arc<Self>) {
        let settings = self.settings.lock().await.value();
        *self.gestures.lock().await =
            GestureMachine::new(settings.hold_ms, settings.double_tap_ms);

        let watched = key_code_for(&settings.hotkey_id);
        *self.watched_key.lock().await = watched;
        match watched {
            Some(code) => self.helper.watch(code).await,
            None => self.helper.unwatch().await,
        }
        self.apply_polish_shortcut(&settings.polish_shortcut).await;
        self.patch_status(|status| status.binding = settings.hotkey_id.clone())
            .await;
    }

    /// A lone tap only resolves once its window closes, so the machine has to
    /// be polled rather than purely event-driven.
    fn spawn_tick_loop(self: &Arc<Self>) {
        let this = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut ticker = interval(TICK);
            loop {
                ticker.tick().await;
                let command = this.gestures.lock().await.tick(Instant::now());
                if let Some(command) = command {
                    this.run_command(command).await;
                }
            }
        });
    }

    async fn handle_key(self: &Arc<Self>, phase: &str, key_code: i64, at: Instant) {
        // The helper already filters, but a stale watch could still deliver
        // the wrong key after a binding change.
        if *self.watched_key.lock().await != Some(key_code) {
            return;
        }
        let command = {
            let mut gestures = self.gestures.lock().await;
            match phase {
                "down" => gestures.key_down(at),
                // Another key went down while ours was held: a shortcut.
                "chord" => gestures.chord(),
                _ => gestures.key_up(at),
            }
        };
        if let Some(command) = command {
            self.run_command(command).await;
        }
    }

    async fn handle_helper_event(self: &Arc<Self>, event: HelperEvent) {
        match event {
            HelperEvent::Ready => {
                let running = self.helper.is_running().await;
                self.patch_status(|status| status.running = running).await;
                self.apply_settings().await;
            }
            // Handled in order by the key queue set up in `start`.
            HelperEvent::Key { .. } => {}
            HelperEvent::Tap {
                active,
                listening,
                reason,
            } => {
                if !active {
                    if let Some(reason) = reason {
                        eprintln!("hotkey tap inactive: {reason}");
                    }
                }
                // Report whether the shortcut can actually fire, not merely
                // whether a tap object was created.
                self.patch_status(|status| status.tap_active = active && listening)
                    .await;
            }
            HelperEvent::Permissions {
                accessibility,
                input_monitoring,
                microphone,
            } => {
                self.patch_status(|status| {
                    status.accessibility = accessibility;
                    status.input_monitoring = input_monitoring;
                    status.microphone = microphone;
                })
                .await;
            }
            HelperEvent::Paste { ok, reason } => {
                // Said either way. A paste that the helper accepted and an app
                // that ignored it look identical from here, and only one of
                // them is Waveform's problem.
                self.logs.push(
                    &self.app,
                    if ok { "info" } else { "error" },
                    "paste",
                    match (&ok, reason.as_deref()) {
                        (true, _) => "The helper pressed ⌘V into the focused app.".to_string(),
                        (false, Some(reason)) => format!("The paste was refused: {reason}"),
                        (false, None) => "The paste was refused.".to_string(),
                    },
                );
                if ok {
                    return;
                }
                // Dictation appears to work and then nothing arrives, which
                // reads as the app being broken rather than as a permission
                // that was never granted. Say so, and offer the system dialog.
                if reason.as_deref() == Some("accessibility") {
                    self.helper.refresh_permissions().await;
                    self.report_error(
                        "Waveform needs Accessibility permission to paste into other apps. \
                         Grant it in Settings → Shortcut.",
                    )
                    .await;
                    self.show_overlay().await;
                    self.send_to_overlay("fail", "insert", "hold").await;

                    let mut prompted = self.accessibility_prompted.lock().await;
                    if !*prompted {
                        *prompted = true;
                        self.helper.request_permission("accessibility").await;
                    }
                }
            }
            HelperEvent::Correction { before, after } => self.learn_from_correction(&before, &after).await,
            HelperEvent::Debug { message } => self.logs.info(&self.app, "helper", message),
            HelperEvent::Selection { .. } => {}
        }
    }

    /// A word the user fixed where the dictation landed becomes a term, with
    /// what the engine heard as its mis-hearing. Only word-for-word
    /// substitutions count; a rewording or a deletion teaches nothing.
    async fn learn_from_correction(&self, before: &str, after: &str) {
        self.logs.info(
            &self.app,
            "dictionary",
            format!("correction seen: {:?} → {:?}", short(before), short(after)),
        );
        if self.settings.lock().await.value().dictionary_learning == "off" {
            self.logs.info(&self.app, "dictionary", "learning is off; ignored");
            return;
        }
        let suggestions = match self.dictionary.lock().await.suggestions_for(before, after) {
            Ok(suggestions) => suggestions,
            Err(error) => {
                self.logs.error(&self.app, "dictionary", error);
                return;
            }
        };
        if suggestions.is_empty() {
            self.logs.info(
                &self.app,
                "dictionary",
                "no word-for-word substitution in that edit (rewording, case, punctuation or a known term); nothing learned",
            );
            return;
        }
        // Cheap checks first, then a model for what they let through. The
        // store is not held across the model's answer.
        let mut worth_learning = Vec::new();
        for suggestion in suggestions {
            if let Some(reason) = dictionary::screen(&suggestion) {
                self.logs.info(
                    &self.app,
                    "dictionary",
                    format!("skipped {:?} (heard as {:?}): {reason}", suggestion.text, suggestion.heard_as),
                );
                continue;
            }
            match self.rewriter.judge_term(&suggestion.heard_as, &suggestion.text, after).await {
                Some(false) => {
                    self.logs.info(
                        &self.app,
                        "dictionary",
                        format!("skipped {:?} (heard as {:?}): the AI check said it is not a term", suggestion.text, suggestion.heard_as),
                    );
                    continue;
                }
                Some(true) => self.logs.info(&self.app, "dictionary", format!("the AI check kept {:?}", suggestion.text)),
                None => {}
            }
            worth_learning.push(suggestion);
        }
        if worth_learning.is_empty() {
            return;
        }
        let mut store = self.dictionary.lock().await;
        let mut learned: Vec<LearnedTerm> = Vec::new();
        for suggestion in worth_learning {
            match store.add(&suggestion.text, std::slice::from_ref(&suggestion.heard_as), dictionary::Source::Learned) {
                Ok(terms) => {
                    self.logs.info(
                        &self.app,
                        "dictionary",
                        format!("learned {:?} (heard as {:?})", suggestion.text, suggestion.heard_as),
                    );
                    if let Some(term) = terms.iter().find(|term| term.text.eq_ignore_ascii_case(&suggestion.text)) {
                        learned.push(LearnedTerm {
                            id: term.id,
                            text: term.text.clone(),
                            heard_as: suggestion.heard_as.clone(),
                        });
                    }
                }
                Err(error) => self.logs.error(&self.app, "dictionary", error),
            }
        }
        if learned.is_empty() {
            return;
        }
        let terms = store.terms().unwrap_or_default();
        drop(store);
        let _ = self.app.emit("dictionary-changed", terms);
        let names = learned.iter().map(|term| format!("“{}”", term.text)).collect::<Vec<_>>().join(", ");
        let ids = learned.iter().map(|term| term.id).collect();
        let _ = self.app.emit("dictionary-learned", learned);
        self.notice(Notice {
            text: format!("Added {names}"),
            duration_ms: 3_000,
            action: Some(NoticeAction::UndoDictionary { ids }),
        })
        .await;
    }

    /// Shows a notice beside the Wave Bar, bringing the overlay up for it if
    /// the bar is resting hidden. The overlay says when it is done, and
    /// `notice_done` puts things back.
    pub async fn notice(&self, notice: Notice) {
        self.show_overlay().await;
        let _ = self.app.emit_to(OVERLAY_LABEL, "overlay-notice", notice);
    }

    /// The notice has gone; hide the overlay again unless something else
    /// wants it on screen.
    pub async fn notice_done(&self) {
        let busy = self.session.lock().await.is_some();
        let always = self.settings.lock().await.value().show_flow_bar_always;
        if !busy && !always {
            self.hide_overlay();
        }
    }

    async fn run_command(self: &Arc<Self>, command: Command) {
        match command {
            Command::Start => self.begin_session("insert", "hold").await,
            Command::Latch => self.promote_to_latched().await,
            Command::HoldUntilSilence => self.hold_until_silence().await,
            Command::Commit => self.end_session("stop").await,
            Command::Discard => self.end_session("cancel").await,
        }
    }

    /// The in-app Start/Stop button: same pipeline, text stays in the app.
    pub async fn toggle_from_app(self: &Arc<Self>) {
        if self.session.lock().await.is_some() {
            // Route through the machine so a latched gesture is cleared too.
            self.gestures.lock().await.stop();
            self.end_session("stop").await;
            return;
        }
        self.begin_session("transcript", "latched").await;
    }

    /// The floating microphone starts hands-free dictation in the focused app.
    pub async fn start_from_overlay(self: &Arc<Self>) {
        self.begin_session("insert", "latched").await;
    }

    /// Accept only ends an existing session; repeated clicks cannot start one.
    pub async fn accept_from_overlay(self: &Arc<Self>) {
        self.gestures.lock().await.stop();
        self.end_session("stop").await;
    }

    /// Pastes the most recent dictation into whatever is frontmost.
    ///
    /// A dictation that went to the wrong place, or that the user wants twice,
    /// otherwise means opening the window and copying it out of the history.
    pub async fn paste_last(self: &Arc<Self>) {
        let text = {
            let history = self.history.lock().await;
            // A failed attempt's row is not something anyone said.
            history
                .entries()
                .unwrap_or_default()
                .into_iter()
                .find(|entry| entry.has_words())
                .map(|entry| entry.text)
        };
        let Some(text) = text else { return };
        self.helper.paste(&text).await;
    }

    /// Ends a running session and rewrites what was said before inserting it.
    pub async fn stop_and_polish(self: &Arc<Self>) {
        if self.session.lock().await.is_none() {
            return;
        }
        *self.rewrite_pending.lock().await = true;
        self.gestures.lock().await.stop();
        self.end_session("stop").await;
    }

    /// Abandons a running session and drops whatever it had transcribed.
    pub async fn cancel_from_app(self: &Arc<Self>) {
        if self.session.lock().await.is_none() {
            return;
        }
        self.gestures.lock().await.cancel();
        self.end_session("cancel").await;
    }

    /// Asks the overlay to re-transcribe held clips from a failed attempt.
    ///
    /// The window is frontmost when this is pressed, so inserting would paste
    /// into Waveform itself; the words go to the transcript instead.
    pub async fn retry_from_app(self: &Arc<Self>) {
        self.send_to_overlay("retry", "transcript", "hold").await;
    }

    /// Asks the overlay to drop held clips from a failed attempt.
    pub async fn dismiss_retry_from_app(self: &Arc<Self>) {
        self.send_to_overlay("dismiss-retry", "insert", "hold").await;
    }

    pub async fn preview_indicator(self: &Arc<Self>) {
        self.show_overlay().await;
        self.send_to_overlay("preview", "transcript", "hold").await;
    }

    /// Makes the Wave Bar persist while idle, or removes it immediately.
    pub async fn apply_flow_bar_setting(self: &Arc<Self>) {
        if self.settings.lock().await.value().show_flow_bar_always {
            self.show_overlay().await;
            self.send_to_overlay("idle", "insert", "hold").await;
        } else {
            self.hide_overlay();
        }
    }

    async fn begin_session(self: &Arc<Self>, sink: &str, mode: &str) {
        {
            let mut session = self.session.lock().await;
            if session.is_some() {
                return;
            }
            *session = Some(Session {
                sink: sink.into(),
                mode: mode.into(),
                stop_when_speech_ends: false,
            });
        }
        // A prior attempt may still hold audio (empty ASR waiting on Retry).
        // Starting again must not erase it: flush first so history keeps a row.
        if std::mem::replace(&mut *self.retry_held.lock().await, false) {
            self.flush_pending().await;
        }
        // After that flush, which still pastes into the previous session's app.
        *self.paste_target.lock().await = crate::focus::frontmost_other_app();
        *self.generation.lock().await += 1;
        self.pending.lock().await.clear();
        self.pending_audio.lock().await.clear();
        *self.pending_sink.lock().await = sink.to_string();
        *self.discard_pending.lock().await = false;
        *self.rewrite_pending.lock().await = false;

        let updated = self.stats.lock().await.record_session();
        let _ = self.app.emit("stats-changed", updated);

        // Start the engine alongside the microphone rather than before it. The
        // model is only needed once a phrase completes, so loading it here
        // costs nothing at the start of a session and nothing at all until the
        // first one. Stage changes drive the interface's loading state.
        let models = self.models.clone();
        tauri::async_runtime::spawn(async move {
            let _ = models.start().await;
        });

        // Show first, then open the microphone. A hidden WKWebView will start
        // capture, then restart it when the window appears, which is the
        // menu-bar icon blinking twice. getUserMedia is now a plain input and
        // does not need that head start.
        self.show_overlay().await;
        self.send_to_overlay("start", sink, mode).await;
        self.capture_escape().await;
    }

    /// Keeps a tapped session open until the speaker pauses.
    ///
    /// It stays a hold session to look at. Showing it as latched, with Accept
    /// and Cancel, made a short press look like a double tap that had locked.
    async fn hold_until_silence(self: &Arc<Self>) {
        let (sink, mode) = {
            let mut session = self.session.lock().await;
            let Some(current) = session.as_mut() else { return };
            current.stop_when_speech_ends = true;
            (current.sink.clone(), current.mode.clone())
        };
        self.send_to_overlay("tap", &sink, &mode).await;

        let generation = *self.generation.lock().await;
        let this = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(TAP_SESSION_TIMEOUT).await;
            if *this.generation.lock().await != generation {
                return;
            }
            if this.session.lock().await.is_none() {
                return;
            }
            this.gestures.lock().await.stop();
            this.end_session("stop").await;
        });
    }

    async fn promote_to_latched(self: &Arc<Self>) {
        let sink = {
            let mut session = self.session.lock().await;
            let Some(current) = session.as_mut() else { return };
            current.mode = "latched".into();
            current.sink.clone()
        };
        self.send_to_overlay("start", &sink, "latched").await;
    }

    async fn end_session(self: &Arc<Self>, action: &str) {
        let Some(session) = self.session.lock().await.take() else {
            return;
        };
        if action == "cancel" {
            *self.discard_pending.lock().await = true;
        }
        self.release_escape().await;
        self.send_to_overlay(action, &session.sink, &session.mode)
            .await;
    }

    /// Escape abandons a dictation without inserting anything.
    ///
    /// Bound only while a session runs: holding it permanently would take
    /// Escape from every other app.
    async fn capture_escape(self: &Arc<Self>) {
        use tauri_plugin_global_shortcut::GlobalShortcutExt;
        let mut bound = self.escape_bound.lock().await;
        if *bound {
            return;
        }

        let this = self.clone();
        let registered = self
            .app
            .global_shortcut()
            .on_shortcut("Escape", move |_app, _shortcut, event| {
                if event.state() != tauri_plugin_global_shortcut::ShortcutState::Pressed {
                    return;
                }
                let handler = this.clone();
                tauri::async_runtime::spawn(async move {
                    if *handler.polishing.lock().await {
                        *handler.polish_cancelled.lock().await = true;
                        return;
                    }
                    handler.cancel_from_app().await;
                });
            })
            .is_ok();
        *bound = registered;
    }

    async fn release_escape(&self) {
        use tauri_plugin_global_shortcut::GlobalShortcutExt;
        let mut bound = self.escape_bound.lock().await;
        if !*bound {
            return;
        }
        let _ = self.app.global_shortcut().unregister("Escape");
        *bound = false;
    }

    /// Binds the polish accelerator, releasing only the previous one.
    pub async fn apply_polish_shortcut(&self, accelerator: &str) {
        use tauri_plugin_global_shortcut::GlobalShortcutExt;
        let mut current = self.polish_accelerator.lock().await;
        if current.as_deref() == Some(accelerator) {
            return;
        }
        if let Some(previous) = current.take() {
            let _ = self.app.global_shortcut().unregister(previous.as_str());
        }
        if accelerator == "none" {
            return;
        }

        let app = self.app.clone();
        let registered = self
            .app
            .global_shortcut()
            .on_shortcut(accelerator, move |_app, _shortcut, event| {
                if event.state() != tauri_plugin_global_shortcut::ShortcutState::Pressed {
                    return;
                }
                let dictation = app.state::<crate::AppState>().dictation.clone();
                tauri::async_runtime::spawn(async move {
                    dictation.polish_selection().await;
                });
            })
            .is_ok();
        if registered {
            *current = Some(accelerator.to_string());
        } else {
            eprintln!("could not bind the polish shortcut {accelerator}; another app may own it");
        }
    }

    pub async fn on_overlay_state(self: &Arc<Self>, status: DictationStatus) {
        *self.retry_held.lock().await = status.state == "error" && status.can_retry;
        if status.state == "idle" {
            if self.session.lock().await.take().is_some() {
                // The overlay stopped on its own, e.g. a device error; resync.
                self.gestures.lock().await.reset();
            }

            // A rewrite is a network round trip, so the indicator stays up for
            // it. Otherwise Wave Bar decides whether idle state remains visible.
            let rewriting = self.will_rewrite().await;
            if rewriting {
                self.send_to_overlay("busy", "insert", "hold").await;
            }

            // Idle means every queued transcription has finished, which makes
            // it the point at which the whole dictation is known.
            self.flush_pending().await;

            if self.settings.lock().await.value().show_flow_bar_always {
                self.send_to_overlay("idle", "insert", "hold").await;
            } else {
                self.hide_overlay();
            }
        }
        let _ = self.app.emit_to(
            MAIN_LABEL,
            "dictation-update",
            DictationUpdate {
                status,
                phrase: None,
            },
        );
    }

    /// Stashes phrase audio before the engine returns words.
    pub async fn on_overlay_clip(self: &Arc<Self>, wav: Vec<u8>) {
        if wav.len() > 44 {
            self.pending_audio.lock().await.push(wav);
        }
    }

    /// Collects a finished phrase. Nothing is delivered until the session ends.
    pub async fn on_overlay_phrase(self: &Arc<Self>, phrase: DictationPhrase) {
        let trimmed = phrase.text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        *self.pending_sink.lock().await = phrase.sink;
        self.pending.lock().await.push((trimmed, phrase.speech_ms));

        // A completed phrase means the speaker paused, which is what a tapped
        // session was waiting for.
        self.end_if_tapped().await;
    }

    /// The speaker paused with nothing said, or never started.
    pub async fn on_overlay_pause(self: &Arc<Self>) {
        self.end_if_tapped().await;
    }

    /// Ends a tapped session, which was only waiting for the speaker to pause.
    async fn end_if_tapped(self: &Arc<Self>) {
        let tapped = self
            .session
            .lock()
            .await
            .as_ref()
            .map(|session| session.stop_when_speech_ends)
            .unwrap_or(false);
        if tapped {
            self.gestures.lock().await.stop();
            self.end_session("stop").await;
        }
    }

    /// Whether the buffered text is about to be sent to a model.
    async fn will_rewrite(&self) -> bool {
        if self.pending.lock().await.is_empty() || *self.discard_pending.lock().await {
            return false;
        }
        if *self.pending_sink.lock().await != "insert" {
            return false;
        }
        if !self.rewriter.is_configured().await {
            return false;
        }
        self.settings.lock().await.value().transform_on_dictate
            || *self.rewrite_pending.lock().await
    }

    /// Delivers everything said during the session as one piece of text.
    ///
    /// Joining first also means the model rewrite sees whole sentences rather
    /// than fragments split at a pause, and costs one request instead of one
    /// per phrase.
    ///
    /// Audio without words still becomes a history row: the recording is what
    /// Retry needs, and disappearing without a trace is worse than a
    /// placeholder the user can re-run.
    async fn flush_pending(self: &Arc<Self>) {
        let (phrases, speech_ms): (Vec<String>, Vec<u64>) = self.pending.lock().await.drain(..).unzip();
        let clips: Vec<Vec<u8>> = self.pending_audio.lock().await.drain(..).collect();
        let discard = std::mem::replace(&mut *self.discard_pending.lock().await, false);
        if discard {
            return;
        }
        if phrases.is_empty() {
            let Some(wav) = crate::history::concat_mono_wavs(&clips) else {
                return;
            };
            let speech_model = self.settings.lock().await.value().model_id;
            self.save_dictation(NewDictation {
                transcribed: "",
                polished: None,
                speech_model: &speech_model,
                polish_model: None,
                wav: Some(wav.as_slice()),
            })
            .await;
            return;
        }

        let sink = self.pending_sink.lock().await.clone();
        let joined = phrases.join(" ");

        // A failed rewrite falls back to the raw transcript rather than
        // dropping what was just said.
        let mut text = joined.clone();
        let asked = std::mem::replace(&mut *self.rewrite_pending.lock().await, false);
        if sink == "insert" || asked {
            // An explicit press of polish rewrites regardless of the standing
            // setting; otherwise the setting decides.
            let outcome = if asked {
                self.rewriter.polish(&joined).await.map(Some)
            } else {
                self.rewriter.clean_up_dictation(&joined).await
            };
            match outcome {
                Ok(Some(cleaned)) => text = cleaned,
                Ok(None) => {}
                Err(message) => self.report_error(&message).await,
            }
        }

        if sink == "insert" {
            self.return_focus_to_target().await;
            self.helper.paste(&format!("{text} ")).await;
        }

        // Counted per phrase so the Activity figures still describe speech
        // rather than sessions.
        let mut stats = None;
        for (phrase, &speech_ms) in phrases.iter().zip(&speech_ms) {
            stats = Some(self.stats.lock().await.record_phrase(phrase, speech_ms));
        }
        if let Some(stats) = stats {
            let _ = self.app.emit("stats-changed", stats);
        }

        let wav = crate::history::concat_mono_wavs(&clips);
        let settings = self.settings.lock().await.value();
        let polished = (text != joined).then_some(text.as_str());
        let polish_model = if settings.polish_engine == "local" {
            settings.local_model_id.as_str()
        } else {
            settings.open_router_model.as_str()
        };
        self.save_dictation(NewDictation {
            transcribed: &joined,
            polished,
            speech_model: &settings.model_id,
            polish_model: polished.map(|_| polish_model),
            wav: wav.as_deref(),
        })
        .await;

        let _ = self.app.emit_to(
            MAIN_LABEL,
            "dictation-update",
            DictationUpdate {
                status: DictationStatus {
                    state: "idle".into(),
                    sink: sink.clone(),
                    mode: "hold".into(),
                    message: None,
                    can_retry: false,
                },
                phrase: Some(DictationPhrase { text, sink, speech_ms: 0 }),
            },
        );
    }

    /// Puts the dictated-into app back in front when Waveform's window took it.
    ///
    /// Only Waveform is stepped over: switching to some other app on purpose
    /// still sends the words there, as it always has.
    async fn return_focus_to_target(&self) {
        if !crate::focus::waveform_is_frontmost() {
            return;
        }
        let Some(pid) = *self.paste_target.lock().await else {
            return;
        };
        if !crate::focus::activate(pid) {
            return;
        }
        // Activation is asynchronous; the keystroke must not beat it.
        for _ in 0..20 {
            if crate::focus::frontmost_pid() == Some(pid) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        // The app restores its focused field once it is key, a beat later.
        tokio::time::sleep(Duration::from_millis(120)).await;
    }

    /// Rewrites whatever is selected in the focused app, in place.
    pub async fn polish_selection(self: &Arc<Self>) {
        if *self.polishing.lock().await {
            return;
        }
        if self.session.lock().await.is_some() {
            self.report_error("Finish dictating before polishing.").await;
            return;
        }
        if !self.rewriter.is_configured().await {
            // What is missing depends on which engine is selected, so the
            // rewriter says it rather than this.
            let reason = self.rewriter.not_ready_message().await;
            self.fail_with(&reason).await;
            return;
        }

        *self.polishing.lock().await = true;
        *self.polish_cancelled.lock().await = false;
        self.capture_escape().await;

        // Copy first, while the focused app is still frontmost. Showing the
        // HUD before ⌘C put a WKWebView on screen as the pasteboard changed,
        // which froze the app when polish ran with no dictation session.
        let outcome = async {
            let selection = self.helper.request_selection().await?;
            if *self.polish_cancelled.lock().await {
                return Err("Cancelled.".to_string());
            }
            // Each step says what it did. Polish runs with the window closed
            // and finishes by pasting into someone else's app, so when it
            // appears to do nothing this log is the only account of which step
            // that was.
            self.logs.info(
                &self.app,
                "polish",
                format!("Read {} characters from the focused app.", selection.chars().count()),
            );
            self.show_overlay().await;
            self.send_to_overlay("busy", "insert", "hold").await;

            let started = std::time::Instant::now();
            let polished = self.rewriter.polish(&selection).await?;
            let took = started.elapsed();
            if *self.polish_cancelled.lock().await {
                return Err("Cancelled.".to_string());
            }
            if polished == selection {
                // Not a failure, and not nothing either: pasting the same words
                // back would be a change to undo for no reason, and saying so
                // is what distinguishes it from a shortcut that misfired.
                let note = "The text came back unchanged, so nothing was pasted.";
                self.logs
                    .info(&self.app, "polish", format!("{note} ({took:.1?})"));
                self.report_note(note).await;
                return Ok(());
            }
            self.logs.info(
                &self.app,
                "polish",
                format!(
                    "Rewritten in {took:.1?}; pasting {} characters.",
                    polished.chars().count()
                ),
            );
            self.helper.paste(&polished).await;
            Ok::<(), String>(())
        }
        .await;

        self.release_escape().await;

        match outcome {
            Ok(()) => self.send_to_overlay("stop", "insert", "hold").await,
            Err(message) if message == "Cancelled." => {
                self.send_to_overlay("cancel", "insert", "hold").await;
            }
            Err(message) => self.fail_with(&message).await,
        }

        *self.polishing.lock().await = false;
    }

    /// Called as quit begins, so no paste lands in the app that comes forward.
    pub fn stop_typing(&self) {
        self.helper.stop_typing();
    }

    pub async fn request_permission(&self, scope: &str) {
        self.helper.request_permission(scope).await;
    }

    pub async fn refresh_permissions(&self) {
        self.helper.refresh_permissions().await;
    }

    async fn show_overlay(&self) {
        let settings = self.settings.lock().await.value();
        let Some(overlay) = self.app.get_webview_window(OVERLAY_LABEL) else {
            return;
        };
        crate::place_overlay(&overlay, &settings);
        // Never focus it: focus must stay with the app being dictated into, or
        // the synthetic paste lands in Waveform.
        let _ = overlay.show();
        // Not `set_always_on_top`: that drops the HUD to the floating level,
        // which is below a full-screen app.
        let window = overlay.clone();
        let _ = overlay.run_on_main_thread(move || {
            if let Err(reason) = crate::panel::keep_above_full_screen(&window) {
                eprintln!("HUD may hide behind full-screen apps: {reason}");
            }
        });
    }

    fn hide_overlay(&self) {
        if let Some(overlay) = self.app.get_webview_window(OVERLAY_LABEL) {
            let _ = overlay.hide();
        }
    }

    async fn send_to_overlay(&self, action: &str, sink: &str, mode: &str) {
        let _ = self.app.emit_to(
            OVERLAY_LABEL,
            "dictation-command",
            DictationCommand {
                action: action.into(),
                sink: sink.into(),
                mode: mode.into(),
                message: None,
            },
        );
    }

    /// Shows the failure on the pill and says what it was.
    ///
    /// A polish that goes wrong usually goes wrong with the app window closed,
    /// where a red pill is the only thing anybody sees: that reads as the
    /// shortcut doing nothing. So the reason travels with it, to the window if
    /// one is open and to the log either way, where it can be read afterwards.
    async fn fail_with(&self, message: &str) {
        self.logs.error(&self.app, "polish", message.to_string());
        self.report_error(message).await;
        self.show_overlay().await;
        let _ = self.app.emit_to(
            OVERLAY_LABEL,
            "dictation-command",
            DictationCommand {
                action: "fail".into(),
                sink: "insert".into(),
                mode: "hold".into(),
                message: Some(message.to_string()),
            },
        );
    }

    /// Says something that is not a failure, where a failure would have been
    /// said. The window shows it in the same place; nothing turns red.
    async fn report_note(&self, message: &str) {
        let _ = self.app.emit_to(
            MAIN_LABEL,
            "dictation-update",
            DictationUpdate {
                status: DictationStatus {
                    state: "idle".into(),
                    sink: "insert".into(),
                    mode: "hold".into(),
                    message: Some(message.into()),
                    can_retry: false,
                },
                phrase: None,
            },
        );
    }

    /// Writes a dictation to history and tells the window, or says why not.
    ///
    /// The words were already pasted by the time this runs, so a failure here
    /// is a lost record, not a lost dictation -- worth a message, not a retry.
    /// Saves to history, without the recording when "Save audio" is off.
    async fn save_dictation(&self, mut dictation: NewDictation<'_>) {
        if !self.settings.lock().await.value().save_audio {
            dictation.wav = None;
        }
        match self.history.lock().await.add(dictation) {
            Ok(entries) => {
                let _ = self.app.emit("history-changed", entries);
            }
            Err(message) => self.report_error(&message).await,
        }
    }

    async fn report_error(&self, message: &str) {
        let _ = self.app.emit_to(
            MAIN_LABEL,
            "dictation-update",
            DictationUpdate {
                status: DictationStatus {
                    state: "error".into(),
                    sink: "insert".into(),
                    mode: "hold".into(),
                    message: Some(message.into()),
                    can_retry: false,
                },
                phrase: None,
            },
        );
    }

    async fn patch_status<F: FnOnce(&mut HotkeyStatus)>(&self, patch: F) {
        {
            let mut status = self.status.lock().await;
            patch(&mut status);
        }
        let next = self.snapshot().await;
        let _ = self.app.emit_to(MAIN_LABEL, "hotkey-status-changed", next);
    }
}
