//! Talks to the native macOS hotkey helper.
//!
//! Electron cannot express Fn as an accelerator and neither can Tauri, because
//! the limitation is the OS: only a CGEventTap sees modifier keys pressed while
//! another app is frontmost. The helper is a small Swift process that owns that
//! tap and also performs the synthetic keystrokes, speaking newline-delimited
//! JSON over stdin and stdout. It carried over from the Electron build
//! unchanged.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};
use tokio::sync::{oneshot, Mutex};
use tokio::time::{timeout, Duration};

const SELECTION_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum HelperEvent {
    Ready,
    Key {
        phase: String,
        #[serde(rename = "keyCode")]
        key_code: i64,
    },
    Tap {
        active: bool,
        /// Whether the tap can actually receive events. A tap can be created
        /// while Input Monitoring is denied and then deliver nothing at all.
        #[serde(default = "default_listening")]
        listening: bool,
        #[serde(default)]
        reason: Option<String>,
    },
    Permissions {
        accessibility: bool,
        #[serde(rename = "inputMonitoring")]
        input_monitoring: bool,
        #[serde(default = "default_microphone")]
        microphone: String,
    },
    Paste {
        ok: bool,
        #[serde(default)]
        reason: Option<String>,
    },
    /// The pasted text was edited where it landed: what it was, what it is now.
    Correction {
        before: String,
        after: String,
    },
    /// Something the helper wants in the app log.
    Debug {
        message: String,
    },
    Selection {
        ok: bool,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        reason: Option<String>,
    },
}

/// Maps a binding id to the macOS virtual key code the helper watches.
fn default_listening() -> bool {
    true
}

fn default_microphone() -> String {
    "unknown".to_string()
}

pub fn key_code_for(hotkey_id: &str) -> Option<i64> {
    Some(match hotkey_id {
        "fn" => 63,
        "right-command" => 54,
        "left-command" => 55,
        "right-option" => 61,
        "left-option" => 58,
        "right-shift" => 60,
        _ => return None,
    })
}

/// The binding as the interface names it, for the menu bar. Kept next to
/// `key_code_for` so the two tables are edited together.
#[cfg(not(windows))]
pub fn label_for(hotkey_id: &str) -> Option<&'static str> {
    Some(match hotkey_id {
        "fn" => "Fn",
        "right-command" => "Right Command",
        "left-command" => "Left Command",
        "right-option" => "Right Option",
        "left-option" => "Left Option",
        "right-shift" => "Right Shift",
        _ => return None,
    })
}

/// On Windows the Command keys are Ctrl and the Option keys are Alt; see
/// `hotkey_windows::virtual_key_for`. Fn cannot be watched there.
#[cfg(windows)]
pub fn label_for(hotkey_id: &str) -> Option<&'static str> {
    Some(match hotkey_id {
        "right-command" => "Right Ctrl",
        "left-command" => "Left Ctrl",
        "right-option" => "Right Alt",
        "left-option" => "Left Alt",
        "right-shift" => "Right Shift",
        _ => return None,
    })
}

pub struct HotkeyHelper {
    stdin: Mutex<Option<ChildStdin>>,
    /// Only one selection read may be outstanding: the helper drives the system
    /// pasteboard, so overlapping reads would race over one resource.
    pending_selection: Mutex<Option<oneshot::Sender<Result<String, String>>>>,
    running: Mutex<bool>,
    /// Set once quit begins. The runtime outlives the request by seconds, and
    /// a dictation or polish finishing in that window would press ⌘V into
    /// whichever app macOS activates as Waveform goes away.
    quitting: AtomicBool,
}

impl HotkeyHelper {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            stdin: Mutex::new(None),
            pending_selection: Mutex::new(None),
            running: Mutex::new(false),
            quitting: AtomicBool::new(false),
        })
    }

    pub async fn is_running(&self) -> bool {
        *self.running.lock().await
    }

    /// Spawns the helper and streams its events to `on_event`.
    pub async fn start<F>(self: &Arc<Self>, binary: PathBuf, on_event: F) -> Result<(), String>
    where
        F: Fn(HelperEvent) + Send + Sync + 'static,
    {
        let mut child = Command::new(&binary);
        child.args(helper_args());
        #[cfg(windows)]
        {
            // CREATE_NO_WINDOW: a helper started from the GUI app needs no console.
            child.creation_flags(0x0800_0000);
        }
        let mut child = child
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("Could not start the hotkey helper: {error}"))?;

        let stdout = child.stdout.take().ok_or("Hotkey helper has no stdout.")?;
        *self.stdin.lock().await = child.stdin.take();
        *self.running.lock().await = true;

        let this = self.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                // Unknown or malformed lines are ignored rather than fatal, so a
                // future helper version cannot take the app down.
                let Ok(event) = serde_json::from_str::<HelperEvent>(trimmed) else {
                    continue;
                };
                if let HelperEvent::Selection { ok, text, reason } = &event {
                    this.settle_selection(*ok, text.clone(), reason.clone()).await;
                }
                on_event(event);
            }

            *this.running.lock().await = false;
            *this.stdin.lock().await = None;
            this.settle_selection(false, None, Some("stopped".into())).await;
        });

        Ok(())
    }

    pub async fn watch(&self, key_code: i64) {
        self.send(serde_json::json!({ "type": "watch", "keyCode": key_code }))
            .await;
    }

    pub async fn unwatch(&self) {
        self.send(serde_json::json!({ "type": "unwatch" })).await;
    }

    /// Stops every synthetic keystroke from here on. There is no undoing it:
    /// it is only called on the way out.
    pub fn stop_typing(&self) {
        self.quitting.store(true, Ordering::SeqCst);
    }

    fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    pub async fn paste(&self, text: &str) {
        if self.is_quitting() {
            return;
        }
        self.send(serde_json::json!({ "type": "paste", "text": text }))
            .await;
    }

    pub async fn refresh_permissions(&self) {
        self.send(serde_json::json!({ "type": "permissions" })).await;
    }

    pub async fn request_permission(&self, scope: &str) {
        self.send(serde_json::json!({ "type": "request", "scope": scope }))
            .await;
    }

    /// Asks the helper to copy and return the focused app's selection.
    pub async fn request_selection(&self) -> Result<String, String> {
        // Reading the selection presses ⌘C, and ⌘A when nothing is selected.
        if self.is_quitting() {
            return Err("Quitting.".into());
        }
        {
            let pending = self.pending_selection.lock().await;
            if pending.is_some() {
                return Err("Already reading the selection.".into());
            }
        }

        let (sender, receiver) = oneshot::channel();
        *self.pending_selection.lock().await = Some(sender);
        self.send(serde_json::json!({ "type": "read-selection" })).await;

        match timeout(SELECTION_TIMEOUT, receiver).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(_)) => Err("Hotkey helper stopped.".into()),
            Err(_) => {
                *self.pending_selection.lock().await = None;
                Err("Timed out reading the selection.".into())
            }
        }
    }

    async fn settle_selection(&self, ok: bool, text: Option<String>, reason: Option<String>) {
        let Some(sender) = self.pending_selection.lock().await.take() else {
            return;
        };
        let outcome = match (ok, text) {
            (true, Some(text)) if !text.is_empty() => Ok(text),
            _ => Err(describe_selection_failure(reason.as_deref())),
        };
        let _ = sender.send(outcome);
    }

    async fn send(&self, command: serde_json::Value) {
        let mut guard = self.stdin.lock().await;
        let Some(stdin) = guard.as_mut() else { return };
        let line = format!("{command}\n");
        // A dead pipe surfaces as the reader task ending; nothing to do here.
        let _ = stdin.write_all(line.as_bytes()).await;
        let _ = stdin.flush().await;
    }
}

fn describe_selection_failure(reason: Option<&str>) -> String {
    match reason {
        Some("accessibility") => {
            "Accessibility permission is needed to read the selection.".into()
        }
        // The helper selects the focused field itself when nothing is
        // selected, so an empty reply means there was no text where the cursor
        // was -- or that the focus is not somewhere text is typed at all.
        Some("empty") => "There was no text to polish where you were typing.".into(),
        Some("stopped") => "Hotkey helper stopped.".into(),
        _ => "Could not read the selection.".into(),
    }
}

/// Finds the helper binary: bundled beside the app, or built into dist/ in dev.
#[cfg(not(windows))]
pub fn find_helper(resource_dir: Option<&Path>, project_root: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(configured) = std::env::var("WAVEFORM_HOTKEY_BIN") {
        candidates.push(PathBuf::from(configured));
    }
    if let Some(dir) = resource_dir {
        candidates.push(dir.join("waveform-hotkey"));
    }
    candidates.push(project_root.join("dist/native/waveform-hotkey"));

    candidates.into_iter().find(|path| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    })
}

/// On Windows the helper is the app's own executable; see hotkey_windows.rs.
#[cfg(windows)]
pub fn find_helper(_resource_dir: Option<&Path>, _project_root: &Path) -> Option<PathBuf> {
    std::env::current_exe().ok()
}

/// Arguments the helper is started with.
fn helper_args() -> &'static [&'static str] {
    #[cfg(windows)]
    {
        &[crate::hotkey_windows::HELPER_FLAG]
    }
    #[cfg(not(windows))]
    {
        &[]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_bindings_to_virtual_key_codes() {
        assert_eq!(key_code_for("fn"), Some(63));
        assert_eq!(key_code_for("right-option"), Some(61));
        assert_eq!(key_code_for("none"), None);
        assert_eq!(key_code_for("f13"), None);
    }

    #[test]
    fn parses_the_helper_protocol() {
        let key: HelperEvent =
            serde_json::from_str(r#"{"type":"key","phase":"down","keyCode":63}"#).unwrap();
        assert!(matches!(key, HelperEvent::Key { key_code: 63, .. }));

        // A helper predating the microphone field must still parse.
        let permissions: HelperEvent = serde_json::from_str(
            r#"{"type":"permissions","accessibility":true,"inputMonitoring":false}"#,
        )
        .unwrap();
        assert!(matches!(
            &permissions,
            HelperEvent::Permissions { microphone, .. } if microphone == "unknown"
        ));
        assert!(matches!(
            permissions,
            HelperEvent::Permissions {
                accessibility: true,
                input_monitoring: false,
                ..
            }
        ));

        let selection: HelperEvent =
            serde_json::from_str(r#"{"type":"selection","ok":false,"reason":"empty"}"#).unwrap();
        assert!(matches!(selection, HelperEvent::Selection { ok: false, .. }));

        // A tap that exists but cannot receive is not the same as a working one.
        let tap: HelperEvent =
            serde_json::from_str(r#"{"type":"tap","active":true,"listening":false}"#).unwrap();
        assert!(matches!(
            tap,
            HelperEvent::Tap {
                active: true,
                listening: false,
                ..
            }
        ));
    }

    // A future helper version, or stray logging, must not be fatal.
    #[test]
    fn ignores_unknown_messages() {
        assert!(serde_json::from_str::<HelperEvent>(r#"{"type":"future-thing"}"#).is_err());
        assert!(serde_json::from_str::<HelperEvent>("not json").is_err());
    }

    // After quit begins nothing is typed, even with no helper attached: a read
    // would otherwise wait out its timeout instead of refusing at once.
    #[tokio::test]
    async fn types_nothing_once_quitting() {
        let helper = HotkeyHelper::new();
        helper.stop_typing();
        helper.paste("hello").await;
        assert_eq!(helper.request_selection().await, Err("Quitting.".into()));
        assert!(helper.pending_selection.lock().await.is_none());
    }

    #[test]
    fn explains_selection_failures() {
        assert!(describe_selection_failure(Some("empty")).contains("no text to polish"));
        assert!(describe_selection_failure(Some("accessibility")).contains("Accessibility"));
        assert!(describe_selection_failure(None).contains("Could not read"));
    }
}
