import type {
  AiStatus,
  AppStats,
  ModelFit,
  SavedDictation,
  DictationState,
  DictationUpdate,
  HotkeyStatus,
  MicrophoneDevice,
  LogLine,
  ModelEvent,
  ModelStatus,
  PolishModelStatus,
  UpdateEvent,
  DictionaryTerm,
} from "../shared/contracts";
import {
  DEFAULT_HOTKEY_ID,
  HOTKEY_BINDINGS,
  IS_WINDOWS,
  getHotkeyBinding,
  hotkeyKeycap,
  hotkeyMenuLabel,
  isHotkeyBindingId,
  type HotkeyBindingId,
} from "../shared/hotkeys";
import { OS_NAME, THIS_DEVICE } from "../shared/platform";
import {
  defaultSpeechModelFor,
  getSpeechModel,
  isSpeechModelId,
  tinyAsrOfferFor,
  type SpeechModelId,
} from "../shared/models";
import { DEFAULT_LADDER_INDEX, chooseModel } from "../shared/model-ladder";
import {
  SPEECH_LANGUAGES,
  engineHearsLanguage,
  isSpeechLanguage,
  speechLanguageLabel,
  type SpeechLanguageCode,
} from "../shared/languages";
import { microphoneDevices } from "../shared/microphones";
import { installContextMenu, onRowContextMenu } from "./context-menu";
import { audioFileToMonoWav, isAudioFile } from "./audio/file-wav";
import {
  DEFAULT_SETTINGS,
  KEEP_AUDIO_DAYS,
  KEEP_AUDIO_GRACE_MS,
  POLISH_SHORTCUTS,
  type AppSettings,
  type KeepAudioDays,
} from "../shared/settings";
import {
  FIVE_MONTH_WEEKS,
  MILESTONES,
  calendar,
  dayKey,
  insights,
  milestoneProgress,
  shortWords,
  monthBars,
  monthChange,
  monthDelta,
  NO_PACE,
  paceGauge,
  streakCard,
} from "../shared/activity";
import type { Activity } from "../shared/contracts";
import { isPolishLevel, type PolishLevel } from "../shared/polish-levels";
import { DEFAULT_POLISH_MODEL_ID, POLISH_MODELS, isPolishModelId } from "../shared/polish-models";
import {
  DEFAULT_POLISH_PROMPT,
  SUGGESTED_MODELS,
  transformPromptFor,
} from "../shared/prompts";
import { host } from "./host";
import {
  bindMeetings,
  clock,
  importAudioFile,
  meetingsShown,
  openRecordingMeeting,
  showMeetings,
  stopRecording,
} from "./meetings";
import { installTauriBridge } from "./tauri-bridge";

const element = {
  history: requireElement<HTMLElement>("history"),
  emptyState: requireElement<HTMLElement>("empty-state"),
  dictateNote: requireElement<HTMLElement>("dictate-note"),
  shortcutHint: requireElement<HTMLElement>("shortcut-hint"),
  search: requireElement<HTMLElement>("search"),
  searchButton: requireElement<HTMLButtonElement>("search-button"),
  searchField: requireElement<HTMLInputElement>("search-field"),
  settingsButton: requireElement<HTMLButtonElement>("settings-button"),
  settingsPanel: requireElement<HTMLElement>("settings-panel"),
  app: requireElement<HTMLElement>("app-shell"),
  sidebarToggle: requireElement<HTMLButtonElement>("sidebar-toggle"),
  scrim: requireElement<HTMLElement>("scrim"),
  versionLine: requireElement<HTMLElement>("version-line"),
  appBrand: requireElement<HTMLElement>("app-brand"),
  modelList: requireElement<HTMLElement>("model-list"),
  openOpenRouter: requireElement<HTMLButtonElement>("open-openrouter"),
  overlayPreview: requireElement<HTMLButtonElement>("overlay-preview"),
  overlayReset: requireElement<HTMLButtonElement>("overlay-reset"),
  onboard: requireElement<HTMLElement>("onboard"),
  onboardSteps: requireElement<HTMLElement>("onboard-steps"),
  onboardCount: requireElement<HTMLElement>("onboard-count"),
  onboardBar: requireElement<HTMLElement>("onboard-bar"),
  speechLanguage: requireElement<HTMLSelectElement>("speech-language"),
  speechLanguageNote: requireElement<HTMLElement>("speech-language-note"),
  dictationSetup: requireElement<HTMLElement>("dictation-setup"),
  dictationSteps: requireElement<HTMLOListElement>("dictation-steps"),
  dictionaryAdd: requireElement<HTMLFormElement>("dictionary-add"),
  dictionaryText: requireElement<HTMLInputElement>("dictionary-text"),
  dictionaryIntro: requireElement<HTMLElement>("dictionary-intro"),
  dictionarySuggest: requireElement<HTMLElement>("dictionary-suggest"),
  dictionaryTable: requireElement<HTMLElement>("dictionary-table"),
  dictionaryAddButton: requireElement<HTMLButtonElement>("dictionary-add-button"),
  dictionaryCount: requireElement<HTMLElement>("dictionary-count"),
  dictionaryList: requireElement<HTMLUListElement>("dictionary-list"),
  dictionaryEmpty: requireElement<HTMLElement>("dictionary-empty"),
  microphoneSelect: requireElement<HTMLSelectElement>("microphone-select"),
  dictationKeyboard: requireElement<HTMLElement>("dictation-keyboard"),
  dictationKeyboardCaption: requireElement<HTMLElement>("dictation-keyboard-caption"),
  themeToggle: requireElement<HTMLElement>("theme-toggle"),
  menubarToggle: requireElement<HTMLInputElement>("menubar-toggle"),
  launchAtLoginToggle: requireElement<HTMLInputElement>("launch-at-login-toggle"),
  flowBarToggle: requireElement<HTMLInputElement>("flow-bar-toggle"),
  dockToggle: requireElement<HTMLInputElement>("dock-toggle"),
  logView: requireElement<HTMLElement>("log-view"),
  logLatest: requireElement<HTMLButtonElement>("log-latest"),
  logCopy: requireElement<HTMLButtonElement>("log-copy"),
  logClear: requireElement<HTMLButtonElement>("log-clear"),
  updateToggle: requireElement<HTMLInputElement>("update-toggle"),
  saveAudioToggle: requireElement<HTMLInputElement>("save-audio-toggle"),
  hideFromShareToggle: requireElement<HTMLInputElement>("hide-from-share-toggle"),
  keepAudioSelect: requireElement<HTMLSelectElement>("keep-audio-select"),
  keepAudioNote: requireElement<HTMLElement>("keep-audio-note"),
  updateCheck: requireElement<HTMLButtonElement>("update-check"),
  updatePill: requireElement<HTMLButtonElement>("update-pill"),
  tinyAsrOffer: requireElement<HTMLElement>("tinyasr-offer"),
  tinyAsrOfferDetail: requireElement<HTMLElement>("tinyasr-offer-detail"),
  tinyAsrOfferSwitch: requireElement<HTMLButtonElement>("tinyasr-offer-switch"),
  tinyAsrOfferDismiss: requireElement<HTMLButtonElement>("tinyasr-offer-dismiss"),
  updatePillTitle: requireElement<HTMLElement>("update-pill-title"),
  updatePillAction: requireElement<HTMLElement>("update-pill-action"),
  updateHint: requireElement<HTMLElement>("update-hint"),
  updateHintText: requireElement<HTMLElement>("update-hint-text"),
  updateNotes: requireElement<HTMLButtonElement>("update-notes"),
  titlebarUpdate: requireElement<HTMLButtonElement>("titlebar-update"),
  titlebarUpdateLabel: requireElement<HTMLElement>("titlebar-update-label"),
  aboutVersion: requireElement<HTMLElement>("about-version"),
  devReset: requireElement<HTMLElement>("dev-reset"),
  devResetNote: requireElement<HTMLElement>("dev-reset-note"),
  devResetButton: requireElement<HTMLButtonElement>("dev-reset-button"),
  devResetCancel: requireElement<HTMLButtonElement>("dev-reset-cancel"),
  openRepository: requireElement<HTMLButtonElement>("open-repository"),
  openProfile: requireElement<HTMLButtonElement>("open-profile"),
  openDonate: requireElement<HTMLButtonElement>("open-donate"),
  openSite: requireElement<HTMLButtonElement>("open-site"),
  hintKey: requireElement<HTMLElement>("hint-key"),
  emptyHeadline: requireElement<HTMLElement>("empty-headline"),
  emptyHint: requireElement<HTMLElement>("empty-hint"),
  starter: requireElement<HTMLElement>("starter"),
  starterKey: document.querySelector<HTMLElement>(".starter-key")!,
  fnNote: requireElement<HTMLElement>("fn-note"),
  setupBadge: requireElement<HTMLElement>("setup-badge"),
  dropOverlay: requireElement<HTMLElement>("drop-overlay"),
  dropOverlayTitle: requireElement<HTMLElement>("drop-overlay-title"),
  dropOverlayHint: requireElement<HTMLElement>("drop-overlay-hint"),
  dropOverlayText: requireElement<HTMLElement>("drop-overlay-text"),
  dropOverlayCopy: requireElement<HTMLButtonElement>("drop-overlay-copy"),
  dropOverlayClose: requireElement<HTMLButtonElement>("drop-overlay-close"),
  transcribeDropToggle: requireElement<HTMLInputElement>("transcribe-drop-toggle"),
  meetingsToggle: requireElement<HTMLInputElement>("meetings-toggle"),
  navMeetings: requireElement<HTMLElement>("nav-meetings"),
  statWords: requireElement<HTMLElement>("stat-words"),
  streakCardBox: requireElement<HTMLElement>("streak-card"),
  streakCurrent: requireElement<HTMLElement>("streak-current"),
  streakLongest: requireElement<HTMLElement>("streak-longest"),
  activityTip: requireElement<HTMLElement>("activity-tip"),
  milestonePanel: requireElement<HTMLElement>("milestone-panel"),
  activityActiveDays: requireElement<HTMLElement>("activity-active-days"),
  activityCalendar: requireElement<HTMLElement>("activity-calendar"),
  insightHeadline: requireElement<HTMLElement>("insight-headline"),
  insightLede: requireElement<HTMLElement>("insight-lede"),
  milestoneNextLabel: requireElement<HTMLElement>("milestone-next-label"),
  milestoneRemaining: requireElement<HTMLElement>("milestone-remaining"),
  milestonePassed: requireElement<HTMLElement>("milestone-passed"),
  milestoneFill: requireElement<HTMLElement>("milestone-fill"),
  milestoneFrom: requireElement<HTMLElement>("milestone-from"),
  milestoneTo: requireElement<HTMLElement>("milestone-to"),
  monthsChange: requireElement<HTMLElement>("months-change"),
  monthsThis: requireElement<HTMLElement>("months-this"),
  monthBars: requireElement<HTMLElement>("month-bars"),
  paceGauge: requireElement<HTMLElement>("pace-gauge"),
  paceNumber: requireElement<HTMLElement>("pace-number"),
  paceComparison: requireElement<HTMLElement>("pace-comparison"),
  keyInput: requireElement<HTMLInputElement>("key-input"),
  keySave: requireElement<HTMLButtonElement>("key-save"),
  keyRemove: requireElement<HTMLButtonElement>("key-remove"),
  keyState: requireElement<HTMLElement>("key-state"),
  aiModel: requireElement<HTMLSelectElement>("ai-model"),
  polishLevels: requireElement<HTMLElement>("polish-levels"),
  cleanupWhat: requireElement<HTMLElement>("cleanup-what"),
  cleanupTyped: requireElement<HTMLElement>("cleanup-typed"),
  polishLevelHint: requireElement<HTMLElement>("polish-level-hint"),
  polishBlockerText: requireElement<HTMLElement>("polish-blocker-text"),
  polishBlockerAction: requireElement<HTMLButtonElement>("polish-blocker-action"),
  modelTabs: requireElement<HTMLElement>("model-tabs"),
  speechKindCurrent: requireElement<HTMLElement>("speech-kind-current"),
  speechKindState: requireElement<HTMLElement>("speech-kind-state"),
  polishKindCurrent: requireElement<HTMLElement>("polish-kind-current"),
  polishKindState: requireElement<HTMLElement>("polish-kind-state"),
  modelsSpeech: requireElement<HTMLElement>("models-speech"),
  modelsPolish: requireElement<HTMLElement>("models-polish"),
  transformPromptWhere: requireElement<HTMLElement>("transform-prompt-where"),
  transformPromptPreview: requireElement<HTMLElement>("transform-prompt-preview"),
  polishPromptPreview: requireElement<HTMLElement>("polish-prompt-preview"),
  polishShortcut: requireElement<HTMLSelectElement>("polish-shortcut"),
  polishShortcutCaption: requireElement<HTMLElement>("polish-shortcut-caption"),
  polishEngine: requireElement<HTMLElement>("polish-engine"),
  polishModelList: requireElement<HTMLElement>("polish-model-list"),
  promptEditor: requireElement<HTMLElement>("prompt-editor"),
  promptEditorTitle: requireElement<HTMLElement>("prompt-editor-title"),
  promptEditorWhere: requireElement<HTMLElement>("prompt-editor-where"),
  promptEditorBody: requireElement<HTMLTextAreaElement>("prompt-editor-body"),
  promptEditorReset: requireElement<HTMLButtonElement>("prompt-editor-reset"),
  promptEditorSave: requireElement<HTMLButtonElement>("prompt-editor-save"),
  wizard: requireElement<HTMLElement>("wizard"),
  wizardDots: requireElement<HTMLElement>("wizard-dots"),
  wizardNext: requireElement<HTMLButtonElement>("wizard-next"),
  wizardBack: requireElement<HTMLButtonElement>("wizard-back"),
  wizardSkip: requireElement<HTMLButtonElement>("wizard-skip"),
  wizardDownloads: requireElement<HTMLElement>("wizard-downloads"),
  wizardDownloadsText: requireElement<HTMLElement>("wizard-downloads-text"),
  wizardDownloadsTrack: requireElement<HTMLElement>("wizard-downloads-track"),
  wizardDownloadsBar: requireElement<HTMLElement>("wizard-downloads-bar"),
  keypick: requireElement<HTMLElement>("keypick"),
  keypickMore: requireElement<HTMLButtonElement>("keypick-more"),
  wizardFnNote: requireElement<HTMLElement>("wizard-fn-note"),
  wizardChecklist: requireElement<HTMLElement>("wizard-checklist"),
  wizardPermissionsNote: requireElement<HTMLElement>("wizard-permissions-note"),
  practice: requireElement<HTMLElement>("practice"),
  practiceResult: requireElement<HTMLElement>("practice-result"),
  practiceResultText: requireElement<HTMLElement>("practice-result-text"),
  practiceResultCaption: requireElement<HTMLElement>("practice-result-caption"),
};

let settings: AppSettings = DEFAULT_SETTINGS;
let hotkeyStatus: HotkeyStatus | null = null;
let modelReady = false;
let modelLoading = false;
/** The model whose weights are being fetched, so a second press does nothing. */
let downloading: SpeechModelId | null = null;
/**
 * Downloads waiting their turn behind `downloading`.
 *
 * The host fetches one model at a time: parallel transfers share one
 * connection, so none would finish sooner, and the Parakeet and Qwen
 * installers share a Python environment that two at once would corrupt.
 * Without a queue a second Download press did nothing at all.
 */
interface QueuedDownload {
  id: SpeechModelId;
  /** Put into use once it lands; see `downloadModel`. */
  useWhenReady: boolean;
  /** The selection when it was asked for: a later pick overrides it. */
  selectedWhenAsked: SpeechModelId;
  finished: Promise<void>;
  resolve: () => void;
}
let downloadQueue: QueuedDownload[] = [];
/** The same, for the polish models, which are fetched from their own page. */
let polishDownloading: string | null = null;
/** The last thing the host said about the AI side, so a change in one half of
    it -- a key saved, a model downloaded -- can be redrawn with the other. */
let aiStatus: AiStatus | null = null;
/** Whether the chosen model's weights are here, which is a setup step. */
let modelInstalled = false;
/** How big the chosen model's download is, for the step that offers it. */
let modelDownloadSize = "";
/** The same three facts for the polish model, which is a step of its own. */
let polishInstalled = false;
let polishLabel = "";
let polishDownloadSize = "";
/**
 * Whether the catalogue has been read once.
 *
 * Until it has, and until the permissions have come back, nothing is known
 * about whether setup is finished -- and guessing shows the wrong card. An
 * install in daily use would open on the onboarding panel for the length of
 * one round trip and then replace it, which reads as a glitch.
 */
let setupKnown = false;
/** The version the app is running, for the About page and the sidebar. */
let appVersion = "";
/** Whether the About button is asking for a check or installing one. */
let updateAction: "check" | "install" = "check";
/** The last update stage seen, so an error can say "Try Again" to a failed
 *  download or install and "Check Again" to a failed check. */
let lastUpdateStage: UpdateEvent["stage"] | null = null;
/** The release the status line's "What's new" opens. */
let updateNotesVersion: string | null = null;
/** Everything the log has said this session, oldest first. */
let logLines: LogLine[] = [];
/** The log keeps its newest line in view, until the reader scrolls up to read older ones. */
let logPinned = true;
let settingsOpen = false;
/** The Settings page last shown, so closing the prompt editor returns to it. */
let settingsPage = "general";
/** Which instruction the popup is editing, if any. */
let promptEditorKind: "transform" | "polish" | null = null;
/** Whether closing the popup should put the settings panel back where it was. */
let promptEditorFromSettings = false;
let entries: SavedDictation[] = [];
let freshId: string | null = null;
/**
 * A failed dictation whose audio is still held for Retry.
 *
 * Null when there is nothing to retry. Cleared on dismiss, a successful
 * re-transcription, or a new listen.
 */
let pendingRetry: { message: string } | null = null;
/** Active history playback, if any. The list does not re-render for it. */
let playback: {
  id: string;
  audio: HTMLAudioElement;
  context: AudioContext;
  url: string;
  button: HTMLButtonElement;
} | null = null;
/** True while a dropped file is being decoded or transcribed. */
let transcribeBusy = false;
let lifetimeSessions = 0;
let searchOpen = false;
let query = "";
let microphones: MicrophoneDevice[] = [];
/** Which page of the first-run wizard is up, or null when it is not open. */
let wizardStep: WizardStep | null = null;
/** Poll handle for the permissions page; null when that page is not up. */
let permissionWatch: ReturnType<typeof setInterval> | null = null;
/** The polish model's last known state, for the download line under the wizard. */
let wizardPolishModel: PolishModelStatus | null = null;
/** Latest percent for each download, so the wizard can draw a bar. */
let speechPercent = 0;
let polishPercent = 0;
/** Whether the key picker is showing the three keys it does not lead with. */
let keypickExpanded = false;
/**
 * The dictations heard on the practice page, oldest first, one per line of
 * the script. Only what arrives while that page is up counts.
 */
let practiceHeard: SavedDictation[] = [];
/** What the pill is doing, mirrored onto the line being practised. */
let practiceState: DictationState = "idle";
/**
 * Whether the permissions page was entered with something still to grant,
 * which is what lets it move on by itself once the last one is.
 */
let permissionsPending = false;

// Supplies window.waveform under Tauri; a no-op under Electron.
installTauriBridge();
installContextMenu();

void bootstrap();

/**
 * "Reset to a new install", shown only in the dev build. The first press arms
 * it and the second erases, so a stray click cannot wipe a profile.
 */
function bindDevReset(): void {
  const disarm = (): void => {
    element.devResetButton.textContent = "Reset…";
    element.devResetButton.classList.remove("is-danger");
    element.devResetCancel.hidden = true;
  };
  element.devResetCancel.addEventListener("click", disarm);
  element.devResetButton.addEventListener("click", () => {
    if (element.devResetCancel.hidden) {
      element.devResetButton.textContent = "Erase and Relaunch";
      element.devResetButton.classList.add("is-danger");
      element.devResetCancel.hidden = false;
      return;
    }
    element.devResetButton.disabled = true;
    element.devResetCancel.disabled = true;
    element.devResetButton.textContent = "Resetting…";
    host()
      .resetDevInstall()
      .catch((error: unknown) => {
        element.devResetButton.disabled = false;
        element.devResetCancel.disabled = false;
        disarm();
        element.devResetNote.textContent = String(error);
      });
  });
}

/**
 * Rewords the page's fixed text for Windows. The HTML is written for the Mac;
 * the few lines that name macOS features are replaced outright, and the rest
 * only need the machine's name changed.
 */
function applyPlatformWording(): void {
  if (!IS_WINDOWS) return;
  const set = (selector: string, text: string) => {
    const target = document.querySelector<HTMLElement>(selector);
    if (target) target.textContent = text;
  };
  set(
    ".onboard-hint",
    "If the microphone stays off, turn on Settings › Privacy & security › Microphone › Let desktop apps access your microphone.",
  );
  set('.wizard-step[data-step="permissions"] h1', "One switch, then you're in");
  set(
    '.wizard-step[data-step="permissions"] .lede',
    "Windows may ask once for the microphone. This page moves on by itself when it is on.",
  );
  set(
    "#meeting-intro-lede",
    "In the Windows beta, meetings record your microphone only, not what the computer plays. Recording starts right away.",
  );
  set(".about-copy", "Local voice transcription. Your voice stays on this PC.");

  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const before = node.nodeValue ?? "";
    const after = before
      .replace(/\bthis Mac\b/g, "this PC")
      .replace(/\byour Mac\b/g, "your PC")
      .replace(/\bin macOS\b/g, "in Windows");
    if (after !== before) node.nodeValue = after;
  }
}

async function bootstrap(): Promise<void> {
  applyPlatformWording();
  populateSelects();
  wireEvents();
  renderActivityPlaceholder();
  bindActivityTooltip();

  applySettings(await host().getSettings());
  void refreshMicrophones();
  renderStats(await host().getStats());
  void refreshActivity();
  entries = await host().getHistory();
  renderHistory();
  // Falls back to the bare name: a version that failed to load should not be
  // rendered as "Waveform null".
  appVersion = await host().getAppVersion().catch(() => "");
  const appName = await host().getAppName().catch(() => "Waveform");
  document.title = appName;
  element.appBrand.textContent = appName;
  element.versionLine.textContent = appVersion ? `${appName} ${appVersion}` : appName;
  element.aboutVersion.textContent = appVersion ? `${appName} ${appVersion}` : appName;
  announceUpdateIfNew();
  void renderTinyAsrOffer();
  element.devReset.hidden = !(await host().isDevBuild().catch(() => false));
  // Pull the engine's current stage: any event it pushed while this window was
  // still loading is already gone.
  handleModelEvent(await host().getModelState());

  hotkeyStatus = await host().getHotkeyStatus();
  renderHotkeyStatus();
  renderAiStatus(await host().getAiStatus());
  await refreshModelInstalled();
  // Last, because it reads the settings, the lifetime count, the permissions
  // and the catalogue -- and opening on a guess at any of them would show the
  // wrong page and then correct itself, which reads as a glitch.
  maybeOpenWizard();
  // After the wizard, so a page the menu bar asked for lands on top of it.
  void host().mainWindowReady().catch(() => {});
}

function wireEvents(): void {
  wireWizard();
  host().onModelEvent(handleModelEvent);
  host().onPolishModelEvent(showPolishDownloadProgress);
  host().onUpdateEvent(handleUpdateEvent);
  // A download that finished before this window loaded is already waiting.
  void host()
    .getUpdateAvailable()
    .then((version) => {
      if (version) {
        handleUpdateEvent({
          stage: "ready",
          message: `Waveform ${version} is ready`,
          version,
        });
      }
    })
    .catch(() => {});
  host().onLogLine(handleLogLine);
  host().onSettingsChanged(applySettings);
  host().onHotkeyStatusChanged((next) => {
    hotkeyStatus = next;
    renderHotkeyStatus();
  });
  host().onDictationUpdate(handleDictationUpdate);
  navigator.mediaDevices?.addEventListener("devicechange", () => void refreshMicrophones());
  host().onOpenSettings(() => toggleSettings(true));
  host().onOpenMicrophoneSettings(() => toggleSettings(true, "audio"));
  host().onOpenModelSettings(() => showModelsTab("speech"));
  host().onOpenShortcutSettings(() => toggleSettings(true, "dictation"));
  host().onStatsChanged((stats) => {
    renderStats(stats);
    void refreshActivity();
  });
  host().onHistoryChanged((next) => {
    // The newest entry is the one that just landed, so it gets the tint.
    freshId = next.length > entries.length ? (next[0]?.id ?? null) : null;
    entries = next;
    renderHistory();
    if (wizardStep === "practice" && freshId !== null && next[0]) hearPractice(next[0]);
  });
  host().onDictionaryChanged((next) => {
    dictionary = next;
    renderDictionary();
  });
  void host()
    .getDictionary()
    .then((next) => {
      dictionary = next;
      renderDictionary();
    })
    .catch(() => {});

  bindGroup(".nav[aria-label='Sections'] [data-view]", (button) =>
    showView(button.dataset.view ?? "dictate"),
  );
  bindGroup(".modal-nav [data-page]", (button) =>
    showSettingsPage(button.dataset.page ?? "general"),
  );

  // Without this the field blurs on mousedown, closes itself, and the click
  // that followed reopened it: the icon could never close an empty search.
  element.searchButton.addEventListener("mousedown", (event) => event.preventDefault());
  element.searchButton.addEventListener("click", () => toggleSearch(!searchOpen));
  element.searchField.addEventListener("input", () => {
    query = element.searchField.value.trim();
    renderHistory();
  });
  element.searchField.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      toggleSearch(false);
    }
  });
  // Closing an empty field tidies the head; a field with a term in it stays,
  // so clicking an entry does not silently drop the filter behind it.
  element.searchField.addEventListener("blur", () => {
    if (query === "") toggleSearch(false);
  });

  element.settingsButton.addEventListener("click", () => toggleSettings(!settingsOpen));
  element.sidebarToggle.addEventListener("click", () => {
    // Written straight to the grid as well as saved, so the rail folds now
    // rather than after the host has been round-tripped.
    const collapsed = !settings.sidebarCollapsed;
    settings = { ...settings, sidebarCollapsed: collapsed };
    renderSidebarCollapsed();
    void patchSettings({ sidebarCollapsed: collapsed });
  });
  element.scrim.addEventListener("click", () => {
    if (promptEditorKind) togglePromptEditor(false);
    else toggleSettings(false);
  });

  bindDropTranscribe();

  // Tabs on the Models page, and the links elsewhere that open one of them.
  // Delegated: the AI Polish hint rebuilds its link whenever the status does.
  document.addEventListener("click", (event) => {
    const target = event.target as HTMLElement;
    const tab = target.closest<HTMLElement>("[data-model-tab], [data-open-models]");
    const kind = tab?.dataset.modelTab ?? tab?.dataset.openModels;
    if (kind === "speech" || kind === "polish") {
      showModelsTab(kind);
      return;
    }
    const page = target.closest<HTMLElement>("[data-open-settings]")?.dataset.openSettings;
    if (page) {
      toggleSettings(true, page);
      return;
    }
    const view = target.closest<HTMLElement>("[data-open-view]")?.dataset.openView;
    if (view) {
      if (settingsOpen) toggleSettings(false);
      showView(view);
    }
  });

  // Closing the window hides it rather than quitting; a recording must not
  // keep playing from a window nobody can see.
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) stopPlayback();
  });

  // Delegated rather than bound per button: both the onboarding card and the
  // Setup page rebuild their rows whenever a step completes.
  for (const container of [element.onboardSteps, element.dictationSteps]) {
    container.addEventListener("click", (event) => {
      const button = (event.target as HTMLElement).closest<HTMLElement>("[data-fix]");
      if (button) resolveSetupStep(button.dataset.fix ?? "");
    });
  }
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    if (promptEditorKind) togglePromptEditor(false);
    else if (settingsOpen) toggleSettings(false);
  });

  element.modelList.addEventListener("click", (event) => {
    // The card link sits inside the row, so it is checked first: otherwise
    // reading about a model would also switch to it. Download, cancel and
    // delete are the same kind of exception.
    const card = (event.target as HTMLElement).closest<HTMLElement>("[data-card]");
    if (card?.dataset.card) {
      void host().openUrl(card.dataset.card);
      return;
    }
    const remove = (event.target as HTMLElement).closest<HTMLElement>("[data-remove]");
    if (remove?.dataset.remove && isSpeechModelId(remove.dataset.remove)) {
      void deleteModel(remove.dataset.remove);
      return;
    }
    const fetch = (event.target as HTMLElement).closest<HTMLElement>("[data-fetch]");
    if (fetch?.dataset.fetch && isSpeechModelId(fetch.dataset.fetch)) {
      void downloadModel(fetch.dataset.fetch, { useWhenReady: true });
      return;
    }
    const cancel = (event.target as HTMLElement).closest<HTMLElement>("[data-cancel-download]");
    if (cancel) {
      void host().cancelModelDownload();
      return;
    }
    const unqueue = (event.target as HTMLElement).closest<HTMLElement>("[data-cancel-queued]");
    if (unqueue?.dataset.cancelQueued && isSpeechModelId(unqueue.dataset.cancelQueued)) {
      cancelQueuedDownload(unqueue.dataset.cancelQueued);
      return;
    }
    const row = (event.target as HTMLElement).closest<HTMLElement>("[data-model]");
    const id = row?.dataset.model;
    if (!id || !isSpeechModelId(id)) return;
    if (row?.getAttribute("aria-disabled") === "true") return;
    void host().selectModel(id);
  });
  element.polishEngine.addEventListener("click", (event) => {
    const engine = (event.target as HTMLElement).closest<HTMLElement>("[data-engine]")
      ?.dataset.engine;
    if (engine === "local" || engine === "openrouter") {
      void patchSettings({ polishEngine: engine });
    }
  });

  // Installed polish models are chosen by the row; missing ones only by their
  // Download button, so a press meant for the HF link cannot start a fetch.
  element.polishModelList.addEventListener("click", (event) => {
    const card = (event.target as HTMLElement).closest<HTMLElement>("[data-card]");
    if (card?.dataset.card) {
      void host().openUrl(card.dataset.card);
      return;
    }
    const remove = (event.target as HTMLElement).closest<HTMLElement>("[data-remove]");
    if (remove?.dataset.remove && isPolishModelId(remove.dataset.remove)) {
      void deletePolishModel(remove.dataset.remove);
      return;
    }
    const fetch = (event.target as HTMLElement).closest<HTMLElement>("[data-fetch]");
    if (fetch?.dataset.fetch && isPolishModelId(fetch.dataset.fetch)) {
      void downloadPolishModel(fetch.dataset.fetch);
      return;
    }
    const cancel = (event.target as HTMLElement).closest<HTMLElement>("[data-cancel-download]");
    if (cancel) {
      void host().cancelPolishModelDownload();
      return;
    }
    const row = (event.target as HTMLElement).closest<HTMLElement>("[data-model]");
    const id = row?.dataset.model;
    if (!id || !isPolishModelId(id)) return;
    if (row?.getAttribute("aria-disabled") === "true") return;
    void patchSettings({ localModelId: id });
  });

  element.speechLanguage.addEventListener("change", () => {
    const value = element.speechLanguage.value;
    if (isSpeechLanguage(value)) void changeSpeechLanguage(value);
  });
  element.microphoneSelect.addEventListener("change", () => {
    const id = element.microphoneSelect.value;
    const device = microphones.find((candidate) => candidate.id === id);
    void patchSettings({
      microphoneDeviceId: id,
      microphoneDeviceName: device?.label ?? "",
    });
  });
  element.dictationKeyboard.addEventListener("click", (event) => {
    const id = (event.target as HTMLElement).closest<HTMLElement>("[data-hotkey]")?.dataset.hotkey;
    if (isHotkeyBindingId(id)) void patchSettings({ hotkeyId: id });
  });
  element.themeToggle.addEventListener("click", (event) => {
    const theme = (event.target as HTMLElement).closest<HTMLElement>("[data-theme-value]")
      ?.dataset.themeValue;
    if (theme === "system" || theme === "light" || theme === "dark") {
      void patchSettings({ theme });
    }
  });
  // Typing anything means the field no longer holds the placeholder mask.
  element.keyInput.addEventListener("input", () => {
    element.keyInput.dataset.pristine = "false";
    syncKeyButtons();
  });
  // Save is the only way the key changes. Typing edits the field and nothing
  // more, so a half-pasted key cannot be committed by a stray keystroke.
  element.keySave.addEventListener("click", saveApiKey);
  element.keyRemove.addEventListener("click", removeApiKey);
  element.aiModel.addEventListener("change", () => {
    void patchSettings({ openRouterModel: element.aiModel.value });
  });
  // A level is also an instruction, so choosing one writes that instruction.
  // An edit made to the previous level's text is not carried across: it was
  // written about a different amount of rewriting. None writes nothing, so
  // turning polish off and on again leaves an edited instruction alone.
  element.polishLevels.addEventListener("click", (event) => {
    const card = (event.target as HTMLElement).closest<HTMLElement>("[data-level]");
    const level = card?.dataset.level;
    if (!isPolishLevel(level) || level === settings.polishLevel) return;
    void patchSettings(
      level === "none"
        ? { polishLevel: level }
        : { polishLevel: level, transformPrompt: transformPromptFor(level) },
    );
  });
  element.polishShortcut.addEventListener("change", () => {
    const shortcut = element.polishShortcut.value;
    if (shortcut !== settings.polishShortcut) {
      void patchSettings({ polishShortcut: shortcut });
    }
  });
  for (const card of Array.from(
    document.querySelectorAll<HTMLButtonElement>(".prompt-card[data-prompt]"),
  )) {
    card.addEventListener("click", () => {
      const kind = card.dataset.prompt;
      if (kind === "transform" || kind === "polish") togglePromptEditor(true, kind);
    });
  }
  element.promptEditorReset.addEventListener("click", () => {
    if (!promptEditorKind) return;
    element.promptEditorBody.value =
      promptEditorKind === "transform"
        ? transformPromptFor(settings.polishLevel)
        : DEFAULT_POLISH_PROMPT;
    element.promptEditorBody.focus();
  });
  element.promptEditorSave.addEventListener("click", () => {
    if (!promptEditorKind) return;
    const value = element.promptEditorBody.value;
    const patch =
      promptEditorKind === "transform" ? { transformPrompt: value } : { polishPrompt: value };
    void patchSettings(patch).then(() => togglePromptEditor(false));
  });

  element.menubarToggle.addEventListener("change", () => {
    void patchSettings({ menuBarIcon: element.menubarToggle.checked });
  });
  element.launchAtLoginToggle.addEventListener("change", () => {
    void patchSettings({ launchAtLogin: element.launchAtLoginToggle.checked });
  });
  element.flowBarToggle.addEventListener("change", () => {
    void patchSettings({ showFlowBarAlways: element.flowBarToggle.checked });
  });
  element.transcribeDropToggle.addEventListener("change", () => {
    void patchSettings({ transcribeOnDrop: element.transcribeDropToggle.checked });
  });
  element.meetingsToggle.addEventListener("change", () => {
    void patchSettings({ meetingsEnabled: element.meetingsToggle.checked });
  });
  bindDevReset();
  bindDictionary();
  bindMeetings({
    openAiPolish: () => toggleSettings(true, "ai"),
    toast: showToast,
    introSeen: () => settings.meetingsIntroSeen,
    markIntroSeen: () => void patchSettings({ meetingsIntroSeen: true }),
    otherSideAllowed: () => settings.meetingsOtherSideAllowed,
    rememberOtherSide: (allowed) => void patchSettings({ meetingsOtherSideAllowed: allowed }),
  });
  bindRecordingStrip();
  element.logCopy.addEventListener("click", () => {
    const text = logLines
      .map((line) => `${new Date(line.at).toISOString()} ${line.source} ${line.message}`)
      .join("\n");
    void navigator.clipboard.writeText(text);
  });
  // Scrolled away from the foot is reading back; scrolled to it is catching
  // up. The log's own jumps to the foot land there, so they never unpin it.
  element.logView.addEventListener("scroll", () => {
    const view = element.logView;
    logPinned = view.scrollHeight - view.scrollTop - view.clientHeight <= LOG_FOOT_SLACK;
    element.logLatest.hidden = logPinned;
  });
  element.logLatest.addEventListener("click", () => {
    logPinned = true;
    element.logLatest.hidden = true;
    scrollLogToEnd();
  });
  element.logClear.addEventListener("click", () => {
    void host().clearLogs();
    logLines = [];
    renderLogs();
  });
  element.updateToggle.addEventListener("change", () => {
    void patchSettings({ automaticUpdateCheck: element.updateToggle.checked });
  });
  element.saveAudioToggle.addEventListener("change", () => {
    void patchSettings({ saveAudio: element.saveAudioToggle.checked });
  });
  element.hideFromShareToggle.addEventListener("change", () => {
    void patchSettings({ hideFromScreenShare: element.hideFromShareToggle.checked });
  });
  element.keepAudioSelect.addEventListener("change", () => {
    const days = Number(element.keepAudioSelect.value);
    if (KEEP_AUDIO_DAYS.includes(days as KeepAudioDays)) {
      void patchSettings({ keepAudioDays: days as KeepAudioDays });
    }
  });
  element.updateCheck.addEventListener("click", () => {
    if (updateAction === "install") {
      restartToUpdate();
      return;
    }
    void checkForUpdate();
  });
  element.updatePill.addEventListener("click", () => {
    const state = element.updatePill.dataset.state;
    if (state === "ready") {
      restartToUpdate();
    } else if (state === "error") {
      // Checks and downloads afresh; the pill comes back once it is ready.
      element.updatePill.hidden = true;
      void checkForUpdate();
    }
  });
  element.titlebarUpdate.addEventListener("click", restartToUpdate);
  element.tinyAsrOfferSwitch.addEventListener("click", () => void switchToTinyAsr());
  element.tinyAsrOfferDismiss.addEventListener("click", () => {
    setTinyAsrOffer("done");
    element.tinyAsrOffer.hidden = true;
  });
  element.updateNotes.addEventListener("click", () => {
    if (updateNotesVersion) {
      void host().openUrl(
        `https://github.com/vipinsight/waveform/releases/tag/v${updateNotesVersion}`,
      );
    }
  });
  element.openRepository.addEventListener("click", () => {
    void host().openUrl("https://github.com/vipinsight/waveform");
  });
  element.openProfile.addEventListener("click", () => {
    void host().openUrl("https://x.com/vip_iny");
  });
  element.openDonate.addEventListener("click", () => {
    void host().openUrl("https://buymeacoffee.com/vip_iny");
  });
  element.openSite.addEventListener("click", () => {
    void host().openUrl("https://vipinyadav.com");
  });
  element.openOpenRouter.addEventListener("click", () => {
    void host().openUrl("https://openrouter.ai/keys");
  });
  // Both were documented and neither existed. Between them they are the only
  // way to find a Wave Bar that has been dragged somewhere unfortunate, or to
  // see what it looks like without holding the key and saying something.
  element.overlayPreview.addEventListener("click", () => {
    void host().previewIndicator();
  });
  element.overlayReset.addEventListener("click", () => {
    void patchSettings({ overlayX: null, overlayY: null, overlayCx: null, overlayCy: null });
  });
  element.dockToggle.addEventListener("change", () => {
    void patchSettings({ hideDockWhenClosed: !element.dockToggle.checked });
  });

}

/** Wires a set of buttons that behave as one exclusive selection. */
function bindGroup(selector: string, onSelect: (button: HTMLElement) => void): void {
  for (const button of Array.from(document.querySelectorAll<HTMLElement>(selector))) {
    button.addEventListener("click", () => onSelect(button));
  }
}

function showView(view: string): void {
  // Recordings play from the Transcripts list; leaving it leaves them.
  if (view !== "dictate") stopPlayback();
  for (const button of Array.from(
    document.querySelectorAll<HTMLElement>(".nav[aria-label='Sections'] [data-view]"),
  )) {
    const active = button.dataset.view === view;
    if (active) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  for (const id of ["dictate", "dictionary", "meetings", "overview"]) {
    requireElement<HTMLElement>(`view-${id}`).hidden = id !== view;
  }
  // The calendar follows the clock as much as the counts: a day may have
  // turned since the page was last up.
  if (view === "overview") void refreshActivity();
  if (view === "meetings") showMeetings();
  renderRecordingStrip();
}

/** Shows a section of the window, closing Settings if it is over it. */
function openView(view: string): void {
  if (settingsOpen) toggleSettings(false);
  showView(view);
}

/** Which half of the Models page is up: voice to text, or rewriting text. */
let modelsTab: "speech" | "polish" = "speech";

/** Opens Settings on the Models page, on one kind of model. */
function showModelsTab(tab: "speech" | "polish"): void {
  modelsTab = tab;
  for (const button of Array.from(
    element.modelTabs.querySelectorAll<HTMLElement>("[data-model-tab]"),
  )) {
    const active = button.dataset.modelTab === tab;
    button.setAttribute("aria-selected", String(active));
  }
  element.modelsSpeech.hidden = tab !== "speech";
  element.modelsPolish.hidden = tab !== "polish";
  if (settingsOpen) showSettingsPage("models");
  else toggleSettings(true, "models");
}

/**
 * The two cards at the top of the Models page: which model each kind is set
 * to, and the one thing standing between it and working, if anything.
 */
function renderModelKinds(): void {
  element.speechKindCurrent.textContent = getSpeechModel(settings.modelId).label;
  setKindState(
    element.speechKindState,
    setupKnown && !modelInstalled ? "Not downloaded yet" : "In use",
    setupKnown && !modelInstalled,
  );

  const local = settings.polishEngine === "local";
  element.polishKindCurrent.textContent = local
    ? `${polishModelLabel(settings.localModelId)}, on ${THIS_DEVICE}`
    : `${settings.openRouterModel}, through OpenRouter`;
  const level = settings.polishLevel;
  const missing = local
    ? aiStatus !== null && !aiStatus.localReady
      ? "Not downloaded yet"
      : null
    : aiStatus !== null && !aiStatus.hasApiKey
      ? "Needs an OpenRouter key"
      : null;
  if (level === "none") {
    setKindState(element.polishKindState, "Off", false);
  } else if (missing) {
    setKindState(element.polishKindState, missing, true);
  } else {
    setKindState(element.polishKindState, "In use", false);
  }
}

function setKindState(target: HTMLElement, text: string, attention: boolean): void {
  target.textContent = text;
  if (attention) target.dataset.tone = "attention";
  else delete target.dataset.tone;
}


function polishModelLabel(id: string): string {
  return POLISH_MODELS.find((model) => model.id === id)?.label ?? id;
}

function showSettingsPage(page: string): void {
  settingsPage = page;
  for (const button of Array.from(
    document.querySelectorAll<HTMLElement>(".modal-nav [data-page]"),
  )) {
    const active = button.dataset.page === page;
    if (active) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  for (const section of Array.from(
    document.querySelectorAll<HTMLElement>(".settings-page"),
  )) {
    section.hidden = section.dataset.page !== page;
  }
  // Lines pushed while the page was closed are in the buffer, not on screen.
  // Opening it starts at the newest line again.
  if (page === "logs") {
    logPinned = true;
    element.logLatest.hidden = true;
    void loadLogs();
  }
  // Labels are what name the devices, and WebKit hands them over only once
  // the microphone has been asked for.
  if (page === "audio") void refreshMicrophones(true);
  // Both lists describe files on the disk, which arrive while the section is
  // closed -- from a download here, or from a terminal -- so each is re-read on
  // the way in rather than trusted from startup.
  if (page === "models") {
    if (modelsTab === "polish") void renderPolishModels();
    else void renderModels();
  }
}

/**
 * Fills the log page from the buffer Rust holds.
 *
 * Pulled rather than accumulated from events alone: this window can open long
 * after the interesting part, and the engine says most of what matters while
 * it is starting.
 */
async function loadLogs(): Promise<void> {
  logLines = await host().getLogs().catch(() => []);
  renderLogs();
}

function renderLogs(): void {
  const view = element.logView;
  view.replaceChildren(
    ...logLines.map((line) => {
      const row = document.createElement("div");
      const time = document.createElement("b");
      time.textContent = new Date(line.at).toLocaleTimeString([], { hour12: false });
      const source = document.createElement("i");
      source.textContent = ` ${line.source} `;
      const message =
        line.level === "error"
          ? document.createElement("s")
          : document.createElement("span");
      message.textContent = line.message;
      row.append(time, source, message);
      return row;
    }),
  );
  if (logPinned) scrollLogToEnd();
}

/** How near the foot, in pixels, still counts as at the newest line. */
const LOG_FOOT_SLACK = 24;

function scrollLogToEnd(): void {
  element.logView.scrollTop = element.logView.scrollHeight;
}

function handleLogLine(line: LogLine): void {
  logLines.push(line);
  // The same cap Rust keeps, so a long session does not grow this window's
  // copy without bound.
  if (logLines.length > 400) logLines.shift();
  const page = element.logView.closest<HTMLElement>(".settings-page");
  if (page && !page.hidden) renderLogs();
}

/** Says when a newly shortened window starts deleting, so it can be undone. */
function keepAudioNote(next: AppSettings): string {
  const startsAt = (next.keepAudioChangedAt ?? 0) + KEEP_AUDIO_GRACE_MS;
  if (next.keepAudioDays !== 0 && startsAt > Date.now()) {
    const time = new Date(startsAt).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
    return `Nothing is deleted before ${time}, in case you change your mind.`;
  }
  return "Older audio is deleted; the words stay.";
}

async function patchSettings(patch: Partial<AppSettings>): Promise<void> {
  applySettings(await host().updateSettings(patch));
}

function applySettings(next: AppSettings): void {
  settings = next;
  if (next.theme === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = next.theme;

  void renderModels();
  renderLanguageSelect();
  void renderTinyAsrOffer();
  renderMicrophoneSelect();
  renderKeyboard(element.dictationKeyboard, element.dictationKeyboardCaption);
  element.menubarToggle.checked = next.menuBarIcon;
  element.launchAtLoginToggle.checked = next.launchAtLogin;
  element.flowBarToggle.checked = next.showFlowBarAlways;
  element.transcribeDropToggle.checked = next.transcribeOnDrop;
  element.meetingsToggle.checked = next.meetingsEnabled;
  // Meetings lives in Labs: the section appears only once it is switched
  // on, and switching it off while it is open leaves the page rather than
  // showing a section the sidebar no longer offers.
  element.navMeetings.hidden = !next.meetingsEnabled;
  if (!next.meetingsEnabled && !requireElement<HTMLElement>("view-meetings").hidden) showView("overview");
  for (const button of Array.from(
    document.querySelectorAll<HTMLElement>("#dictionary-learning [data-learning]"),
  )) {
    button.setAttribute("aria-checked", String(button.dataset.learning === next.dictionaryLearning));
  }
  element.updateToggle.checked = next.automaticUpdateCheck;
  element.saveAudioToggle.checked = next.saveAudio;
  element.hideFromShareToggle.checked = next.hideFromScreenShare;
  element.keepAudioSelect.value = String(next.keepAudioDays);
  element.keepAudioNote.textContent = keepAudioNote(next);
  element.dockToggle.checked = !next.hideDockWhenClosed;
  renderSidebarCollapsed();
  // Without a menu bar icon there would be no way back to the window.
  element.dockToggle.disabled = !next.menuBarIcon;
  // A model chosen before this list existed is still a valid choice, so it is
  // added rather than silently swapped for the first option.
  if (!SUGGESTED_MODELS.some((model) => model === next.openRouterModel)) {
    element.aiModel.append(new Option(next.openRouterModel, next.openRouterModel));
  }
  element.aiModel.value = next.openRouterModel;
  renderPolishEngine(next.polishEngine);
  renderModelKinds();
  renderPolishLevel(next.polishLevel);
  renderPromptPreviews(next);
  renderPolishShortcut(next.polishShortcut);
  renderThemeToggle(next.theme);

  renderHotkeyLabels();
  renderHotkeyStatus();
  renderOnboard();
  // Every control in the wizard writes through the host and reads back from
  // here, so this is what actually ticks the card that was clicked.
  renderWizard();
  // Choosing a different model can un-finish setup: the new one's weights are
  // very likely not here.
  void refreshModelInstalled();
}

function populateSelects(): void {
  for (const accelerator of POLISH_SHORTCUTS) {
    // The keycap alone, as it appears on the key: "⌥1".
    element.polishShortcut.append(
      new Option(describeAccelerator(accelerator).replace(" + ", ""), accelerator),
    );
  }
  for (const model of SUGGESTED_MODELS) {
    element.aiModel.append(new Option(model, model));
  }
}

/**
 * Browser media APIs own device enumeration; Rust receives this list for tray
 * controls. When `requestLabels` is true, getUserMedia is what surfaces the
 * macOS microphone prompt — opening Privacy settings alone never asks.
 */
async function refreshMicrophones(requestLabels = false): Promise<boolean> {
  try {
    if (requestLabels) {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      stream.getTracks().forEach((track) => track.stop());
    }
    const devices = await navigator.mediaDevices.enumerateDevices();
    microphones = microphoneDevices(devices);
    renderMicrophoneSelect();
    await host().setAvailableMicrophones(microphones);
    return true;
  } catch {
    // Device enumeration is unavailable until WebKit can access media devices.
    // The system-default option remains usable and capture will request access.
    return false;
  }
}

function renderMicrophoneSelect(): void {
  const selected = settings.microphoneDeviceId;
  // The list carries the system default as its first entry, so there is no
  // case for it here.
  element.microphoneSelect.replaceChildren(
    ...microphones.map((device) => new Option(device.displayLabel, device.id)),
  );
  if (microphones.length === 0) {
    element.microphoneSelect.append(new Option("Auto-detect", ""));
  }
  if (selected && !microphones.some((device) => device.id === selected)) {
    element.microphoneSelect.append(
      new Option(`Unavailable: ${settings.microphoneDeviceName || "microphone"}`, selected),
    );
  }
  element.microphoneSelect.value = selected;
}

/** Renders an Electron accelerator the way macOS writes it. */
function describeAccelerator(accelerator: string): string {
  if (accelerator === "none") return "Off";
  return accelerator.replace("Alt+", "⌥ + ");
}

/**
 * A stand-in for a saved key.
 *
 * The key is write-only: it goes to the keychain and is never handed back, so
 * the field can only ever show that one exists. `pristine` marks the mask as
 * untouched, which is what stops Save from writing these bullets in as the key.
 */
const KEY_MASK = "•".repeat(20);

function renderAiStatus(status: AiStatus): void {
  aiStatus = status;
  // Never overwrite an edit in progress: reopening settings used to discard a
  // key that had been typed but not yet saved.
  if (element.keyInput.dataset.pristine !== "false") {
    element.keyInput.value = status.hasApiKey ? KEY_MASK : "";
    element.keyInput.dataset.pristine = "true";
  }
  element.keyState.classList.toggle("key-saved", status.hasApiKey && !status.memoryOnly);

  element.keyState.textContent = status.memoryOnly ? "This session only" : "";

  // Nothing to fetch once there is a key, and the row is long enough already.
  element.openOpenRouter.hidden = status.hasApiKey;
  element.keyRemove.hidden = !status.hasApiKey;
  syncKeyButtons();

  // Nothing above None can run until there is something to run it with, so
  // the levels that need one say where to get it rather than being selectable
  // and then quietly doing nothing.
  const ready = status.engine === "local" ? status.localReady : status.hasApiKey;
  const local = status.engine === "local";
  element.polishBlockerText.textContent = local
    ? `Active needs ${polishModelLabel(status.localModelId)} on ${THIS_DEVICE}.`
    : "Active needs an OpenRouter key.";
  element.polishBlockerAction.textContent = local ? "Download it" : "Add a key";
  element.polishLevelHint.hidden = ready;
  renderModelKinds();
  for (const card of polishLevelCards()) {
    card.disabled = !ready && card.dataset.level !== "none";
  }
}

function polishLevelCards(): HTMLButtonElement[] {
  return Array.from(element.polishLevels.querySelectorAll<HTMLButtonElement>("[data-level]"));
}

function renderPolishLevel(level: PolishLevel): void {
  for (const card of polishLevelCards()) {
    card.setAttribute("aria-checked", String(card.dataset.level === level));
  }
  element.cleanupWhat.textContent =
    level === "none"
      ? "Typed exactly as said."
      : "Filler words and grammar fixed.";
  element.cleanupTyped.textContent =
    level === "none"
      ? "so um i was thinking maybe we could push the demo to thursday the API stuff isn't isn't quite done"
      : "I was thinking maybe we could push the demo to Thursday. The API stuff isn't quite done.";
}

/**
 * Which engine is selected, and therefore which half of the page applies.
 *
 * The two halves are not alternatives to read side by side: a key is nothing to
 * a local model and a download is nothing to a hosted one. So the other half is
 * hidden rather than dimmed.
 */
function renderPolishShortcut(shortcut: string): void {
  element.polishShortcut.value = shortcut;
  element.polishShortcutCaption.textContent =
    shortcut === "none"
      ? ""
      : "With nothing selected, it polishes the whole field.";
}

function renderPolishEngine(engine: AppSettings["polishEngine"]): void {
  for (const button of Array.from(
    element.polishEngine.querySelectorAll<HTMLElement>("[data-engine]"),
  )) {
    button.setAttribute("aria-checked", String(button.dataset.engine === engine));
  }
  for (const section of Array.from(
    document.querySelectorAll<HTMLElement>("[data-engine-only]"),
  )) {
    section.hidden = section.dataset.engineOnly !== engine;
  }
  if (engine === "local") void renderPolishModels();
  // Switching engines changes what "ready" means, and the rows that say so were
  // drawn for the other one.
  if (aiStatus && aiStatus.engine !== engine) {
    void host().getAiStatus().then(renderAiStatus);
  }
}

/**
 * The models the local engine can run, and what it would take to have one.
 *
 * The same rows as the speech catalogue, with fewer numbers on them: there is
 * no runtime to install and no error rate to compare, so what is left is how
 * big the download is and what keeping it loaded costs.
 */
async function renderPolishModels(): Promise<void> {
  const catalog = await host().getPolishModelCatalog().catch(() => []);
  element.polishModelList.replaceChildren(...catalog.map(polishModelRow));
}

function polishModelRow(model: PolishModelStatus): HTMLElement {
  const size = formatBytes(model.downloadBytes);
  const facts = `${size} · ${formatMemory(model.memoryMb)} RAM`;
  const busy = polishDownloading === model.id;

  const pick = document.createElement("button");
  pick.type = "button";
  pick.className = "model-pick";
  pick.dataset.model = model.id;
  // A radio only where there is something to choose. Missing weights are
  // fetched by their own button, so the row itself must not start a download.
  if (model.installed) {
    pick.setAttribute("role", "radio");
    pick.setAttribute("aria-checked", String(model.selected));
    pick.setAttribute("aria-label", `${model.label} — ${facts}`);
  } else {
    pick.setAttribute("aria-disabled", "true");
    pick.setAttribute("aria-label", `${model.label} — ${facts}`);
  }

  const card = document.createElement("button");
  card.type = "button";
  card.className = "model-card";
  card.dataset.card = model.cardUrl;
  card.textContent = "↗";
  card.setAttribute("aria-label", `Open ${model.label} on Hugging Face`);
  card.title = `Open ${model.label} on Hugging Face`;

  const name = document.createElement("span");
  name.className = "model-name";
  const title = document.createElement("strong");
  title.textContent = model.label;
  name.append(title, card);

  const factLine = document.createElement("small");
  factLine.className = "model-facts";
  factLine.textContent = facts;

  const body = document.createElement("span");
  body.className = "model-body";
  body.append(name, factLine);

  const row = document.createElement("div");
  row.className = "model-row";
  row.setAttribute("role", "presentation");
  row.dataset.state = model.installed ? "here" : busy ? "busy" : "download";
  row.append(pick, body);

  if (model.installed && model.selected) {
    const tag = document.createElement("span");
    tag.className = "model-tag";
    tag.dataset.ready = "true";
    tag.textContent = "In use";
    row.append(tag);
  }

  if (busy) {
    row.append(cancelDownloadButton());
  } else if (!model.installed) {
    row.append(fetchButton(model.id, model.label, size));
  } else {
    row.append(installedControls(model.id, model.label, size));
  }

  return row;
}

/**
 * Fetches a polish model, with the row saying how far it has got.
 *
 * One at a time, and the list is rebuilt afterwards either way -- and so is the
 * AI status, because a model arriving is what turns the tidy-everything switch
 * from unavailable into off.
 */
async function downloadPolishModel(id: string): Promise<void> {
  if (polishDownloading) return;
  polishDownloading = id;
  await renderPolishModels();
  try {
    await host().downloadPolishModel(id);
  } catch {
    // Cancelled or failed: the event already said which, and the rebuild below
    // puts the Download button back.
  } finally {
    polishDownloading = null;
    await renderPolishModels();
    renderAiStatus(await host().getAiStatus());
    // It is a setup step now, so its arrival is what closes that row.
    await refreshModelInstalled();
  }
}

/** Progress written next to Cancel — the facts line stays as size and RAM. */
function showPolishDownloadProgress(event: ModelEvent): void {
  polishPercent = Math.round((event.progress ?? 0) * 100);
  if (wizardStep !== null) renderWizardDownloads();
  // The onboarding card carries this model as a step, so it shows the same
  // percentage the speech row does rather than a button that says Download
  // while the file is already arriving.
  const step = element.onboardSteps.querySelector<HTMLElement>('[data-step="polish-model"]');
  const action = step?.querySelector("button");
  if (action) {
    action.textContent = `${polishPercent}%`;
    action.disabled = true;
  }

  const pick = element.polishModelList.querySelector<HTMLElement>(
    `[data-model="${event.modelId}"]`,
  );
  const row = pick?.closest(".model-row");
  if (!row) return;
  const progress = row.querySelector<HTMLElement>(".model-progress");
  if (progress && event.progress !== undefined) {
    progress.textContent = `${Math.round(event.progress * 100)}%`;
  }
}

/** Saves, replaces or removes the key depending on what the field holds. */
function saveApiKey(): void {
  const value = element.keyInput.value.trim();
  if (element.keyInput.dataset.pristine === "true" || !value) return;

  void host()
    .setOpenRouterKey(value)
    .then((status) => {
      element.keyInput.dataset.pristine = "true";
      renderAiStatus(status);
      flash(element.keySave, "Saved");
    });
}

/**
 * Removing is its own button rather than a mode of saving.
 *
 * Saving an empty field used to delete the key, which is a destructive action
 * hidden inside a button that says Save -- and the only sign of which was the
 * word the button flashed afterwards.
 */
function removeApiKey(): void {
  void host()
    .clearOpenRouterKey()
    .then((status) => {
      element.keyInput.dataset.pristine = "true";
      renderAiStatus(status);
    });
}

/** Save is only offered when there is an edit worth saving. */
function syncKeyButtons(): void {
  const edited = element.keyInput.dataset.pristine === "false";
  element.keySave.disabled = !edited || element.keyInput.value.trim().length === 0;
}

/** Briefly confirms an action on the button that triggered it. */
function flash(button: HTMLButtonElement, message: string): void {
  const original = button.textContent;
  button.textContent = message;
  setTimeout(() => {
    button.textContent = original;
  }, 1_400);
}

function renderThemeToggle(theme: AppSettings["theme"]): void {
  for (const button of Array.from(
    element.themeToggle.querySelectorAll<HTMLElement>("[data-theme-value]"),
  )) {
    button.setAttribute("aria-checked", String(button.dataset.themeValue === theme));
  }
}

function renderHotkeyLabels(): void {
  const binding = getHotkeyBinding(settings.hotkeyId);
  const glyph = binding ? hotkeyKeycap(binding) : "—";
  element.hintKey.textContent = glyph;
  element.fnNote.hidden = settings.hotkeyId !== "fn";
}

interface SetupStep {
  id: string;
  done: boolean;
  /** What the step gets you, in the words of someone who has not read a manual. */
  title: string;
  /**
   * What macOS calls the same thing.
   *
   * Said as well as the plain title rather than instead of it: the plain title
   * is what makes the step make sense, and this is the word they have to find
   * in System Settings a second later. Dropping either one strands someone.
   */
  detail: string;
  /** The button, which is a verb. */
  action: string;
  /** How the step reads inside a sentence listing what is missing. */
  label: string;
}

/**
 * Everything that has to be true before dictation works end to end.
 *
 * Ordered the way a person meets them: hear you, put the words somewhere, see
 * the key that starts it, and have something to do the listening with.
 *
 * Typing comes before the shortcut because it is the half people recognise --
 * "it types for you" is the app, while Input Monitoring is the plumbing that
 * notices a key -- and a list that opens with two pieces of plumbing reads as
 * more suspicious than it is.
 *
 * The model is a step like any other because it is one. Weights are not
 * bundled -- the disk image would be half a gigabyte heavier and most of it
 * unwanted -- and nothing downloads them on its own, so an install with three
 * permissions granted and no model is an install that fails on the first
 * phrase with a file path in the error. It used to do exactly that.
 */
function setupSteps(): SetupStep[] {
  const status = hotkeyStatus;
  const model = getSpeechModel(settings.modelId);
  return [
    {
      id: "microphone",
      done: status?.microphone === "granted",
      title: "Let Waveform hear you",
      detail: `Microphone — ${OS_NAME} will ask, and the audio stays on ${THIS_DEVICE}`,
      action: "Allow",
      label: "microphone access",
    },
    // Windows asks for neither: a keyboard hook and synthetic keys need no
    // grant there, and the helper reports both as on. Rows that can only
    // ever show a tick are noise.
    ...(IS_WINDOWS ? [] : [
    {
      id: "accessibility",
      done: status?.accessibility === true,
      title: "Let it type for you",
      detail: "Accessibility — so your words land wherever your cursor is",
      action: "Allow",
      label: "Accessibility",
    },
    {
      id: "input-monitoring",
      done: status?.inputMonitoring === true,
      title: "Let it watch for your shortcut",
      detail: "Input Monitoring — so your key works in every app, not just this one",
      action: "Allow",
      label: "Input Monitoring",
    },
    ]),
    {
      id: "model",
      done: modelInstalled,
      title: "Download a speech model",
      detail: `${model.label}${modelDownloadSize === "" ? "" : ` · ${modelDownloadSize}`} — the part that turns speech into words`,
      action: "Download",
      label: "a speech model",
    },
    // A fifth step only when something is set to rewrite with it. At None no
    // model runs on the dictation path, and through OpenRouter the rewriting
    // happens elsewhere -- in both cases a missing local model stops nothing,
    // and a checklist row for it would be a chore invented out of nothing.
    ...(settings.polishLevel !== "none" && settings.polishEngine === "local"
      ? [
          {
            id: "polish-model",
            done: polishInstalled,
            title: "Download the AI polish model",
            detail: `${polishLabel}${polishDownloadSize === "" ? "" : ` · ${polishDownloadSize}`} — the part that tidies what you said`,
            action: "Download",
            label: "the AI polish model",
          },
        ]
      : []),
  ];
}

/**
 * Whether the chosen model's weights are on this Mac.
 *
 * Kept here rather than asked for at each render: it comes from the catalogue,
 * which is a round trip to the host, and four different things on this page
 * want to know it.
 */
async function refreshModelInstalled(): Promise<void> {
  const catalog = await host().getModelCatalog().catch(() => []);
  const current = catalog.find((model) => model.selected);
  modelInstalled = current ? current.runtimeInstalled && current.weightsInstalled : false;
  modelDownloadSize =
    current && current.downloadBytes !== null ? formatBytes(current.downloadBytes) : "";

  // The polish model is the other half of "can this app do what it is set to
  // do", and it is read here so both halves are known at the same moment --
  // a list that ticks one row a round trip after the other reads as broken.
  await readPolishModel();
  polishInstalled = wizardPolishModel?.installed ?? false;
  polishLabel = wizardPolishModel?.label ?? "";
  polishDownloadSize = wizardPolishModel
    ? formatBytes(wizardPolishModel.downloadBytes)
    : "";

  setupKnown = true;
  renderSetup();
  renderOnboard();
  renderModelKinds();
}

/**
 * The first thing a new install shows, and the thing it keeps showing until
 * dictation actually works.
 *
 * It sits at the top of the page someone lands on, rather than
 * behind a button that opens Settings. Setup used to be three rows inside a
 * modal, reached by pressing "Finish setup" on a card that had already
 * explained nothing -- which is two decisions and a dialog between someone and
 * the first thing they want to do.
 *
 * Each step says what it gets you first and what macOS calls it second. The
 * plain sentence is what makes the step make sense; the macOS term is the one
 * they have to recognise in System Settings ten seconds later.
 */
function renderOnboarding(steps: SetupStep[]): void {
  const done = steps.filter((step) => step.done).length;
  element.onboardCount.textContent = `${done} of ${steps.length}`;
  element.onboardBar.style.width = `${(done / steps.length) * 100}%`;

  const rows = (list: HTMLElement) =>
    list.replaceChildren(...steps.map((step, index) => stepRow(step, index)));
  rows(element.onboardSteps);
  rows(element.dictationSteps);
  element.dictationSetup.hidden = done === steps.length;
}

function stepRow(step: SetupStep, index: number): HTMLLIElement {
      const item = document.createElement("li");
      item.className = "onboard-step";
      item.dataset.done = String(step.done);
      item.dataset.step = step.id;

      const mark = document.createElement("span");
      mark.className = "onboard-mark";
      // The tick replaces the number rather than joining it: a row that is
      // done is no longer a thing with a position in a queue.
      mark.textContent = step.done ? "" : String(index + 1);
      mark.setAttribute("aria-hidden", "true");

      const body = document.createElement("span");
      body.className = "onboard-body";
      const title = document.createElement("strong");
      title.textContent = step.title;
      const detail = document.createElement("small");
      detail.textContent = step.detail;
      body.append(title, detail);

      item.append(mark, body);

      if (!step.done) {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "pill-button is-primary onboard-action";
        button.dataset.fix = step.id;
        // Only the selected model's download is this step's. Another one
        // running (the wizard's prefetch) just means this one queues.
        const selectedState =
          step.id !== "model"
            ? null
            : downloading === settings.modelId
              ? "Downloading…"
              : isQueued(settings.modelId)
                ? "Queued"
                : null;
        button.textContent = selectedState ?? step.action;
        button.disabled = selectedState !== null;
        button.setAttribute("aria-label", `${step.action} ${step.label}`);
        item.append(button);
      }
      return item;
}

function renderSetup(): void {
  const steps = setupSteps();
  const outstanding = steps.filter((step) => !step.done);
  // The wizard draws the same permissions and the same download progress, and
  // a permission granted in System Settings arrives here with nothing else
  // watching for it.
  renderWizard();

  renderOnboarding(steps);
  // On the Transcripts item, where the checklist is, so a step that goes
  // missing later -- a permission reset by an update -- shows from any page.
  element.setupBadge.hidden = outstanding.length === 0;
  element.setupBadge.textContent = String(outstanding.length);

  renderEmptyState();
}

/**
 * Folds the sidebar away, and tells the button what it will do next.
 *
 * The label is the state it moves to rather than the state it is in: a control
 * that reads "sidebar hidden" while the sidebar is showing is a description,
 * and this is a button.
 */
function renderSidebarCollapsed(): void {
  const collapsed = settings.sidebarCollapsed;
  element.app.dataset.sidebar = collapsed ? "collapsed" : "expanded";
  element.sidebarToggle.setAttribute("aria-expanded", String(!collapsed));
  element.sidebarToggle.setAttribute(
    "aria-label",
    collapsed ? "Show sidebar" : "Hide sidebar",
  );

  // Collapsed, the icon is all there is to go on, so each one names itself on
  // hover. Expanded, the label is already beside it and a tooltip repeating it
  // is just something else to wait for.
  for (const item of Array.from(
    document.querySelectorAll<HTMLElement>(".sidebar .nav-item"),
  )) {
    const label = item.querySelector("span")?.textContent?.trim();
    if (collapsed && label) item.title = label;
    else item.removeAttribute("title");
  }
}

/**
 * The models, and what is on this machine for each.
 *
 * All of them, every time. They used to arrive folded, with a `Show every size`
 * button holding back the eleven nobody had downloaded -- which meant the page
 * opened having already decided the question it exists to ask.
 *
 * What makes the full list readable instead is that each row is four facts in
 * one line: how accurate, how big to fetch, how much memory to keep loaded, and
 * a link to the page those came from.
 */
async function renderModels(): Promise<void> {
  const catalog = await host().getModelCatalog().catch(() => []);

  // Group headings come from the catalogue in its own order, so the interface
  // does not hold a second opinion about which groups exist.
  const groups = catalog.reduce<{ heading: string; models: ModelStatus[] }[]>((all, model) => {
    const group = all.find((candidate) => candidate.heading === model.group);
    if (group) group.models.push(model);
    else all.push({ heading: model.group, models: [model] });
    return all;
  }, []);

  const sections = groups.flatMap(({ heading, models }) => {
    const rows = document.createElement("div");
    rows.className = "model-list";
    // One radio group per heading: arrow keys then move within a group rather
    // than sweeping from Parakeet through fourteen Whisper sizes.
    rows.setAttribute("role", "radiogroup");
    rows.setAttribute("aria-label", heading || models.map((model) => model.label).join(", "));
    rows.append(...models.map(modelRow));
    // Parakeet and Qwen sit at the top unnamed: a heading here used to say
    // "Other engines", which made them sound like leftovers.
    if (heading === "") return [rows];
    const title = document.createElement("h2");
    title.className = "model-group";
    title.textContent = heading;
    return [title, rows];
  });

  element.modelList.replaceChildren(...sections);
}

/**
 * A Lucide glyph, built here because these rows are built here.
 *
 * The markup carries its icons inline with `data-icon` naming the Lucide entry
 * it came from; this is the same thing for a row that does not exist until the
 * catalogue arrives.
 */
function icon(name: string, paths: string[]): SVGSVGElement {
  const NS = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("data-icon", name);
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "2");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  for (const d of paths) {
    const path = document.createElementNS(NS, "path");
    path.setAttribute("d", d);
    svg.append(path);
  }
  return svg;
}

/** Lucide `terminal`: the two models the app cannot fetch for you. */
const TERMINAL = ["M12 19h8", "m4 17 6-6-6-6"];

/** Frees installed weights — same pill shape as Download. */
function removeButton(id: string, label: string, size: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "pill-button model-remove";
  button.dataset.remove = id;
  button.textContent = "Remove";
  button.title = size === "" ? `Remove ${label}` : `Remove ${label} — free ${size}`;
  button.setAttribute(
    "aria-label",
    size === "" ? `Remove ${label}` : `Remove ${label} to free ${size}`,
  );
  return button;
}

/**
 * Installed at rest; Remove on hover / focus. Keeps the slot filled so a
 * downloaded row does not look like a missing Download, and only offers
 * destructive action when the pointer is on this control.
 */
function installedControls(id: string, label: string, size: string): HTMLElement {
  const wrap = document.createElement("span");
  wrap.className = "model-installed-controls";

  const installed = document.createElement("span");
  installed.className = "pill-button model-installed";
  installed.textContent = "Installed";
  installed.setAttribute("aria-hidden", "true");

  wrap.append(installed, removeButton(id, label, size));
  return wrap;
}

/** Starts a fetch the row itself no longer does. */
function fetchButton(id: string, label: string, size: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "pill-button model-fetch";
  button.dataset.fetch = id;
  button.textContent = "Download";
  button.title = `Download ${label} — ${size}`;
  button.setAttribute("aria-label", `Download ${label}, ${size}`);
  return button;
}

/** Stops the in-flight fetch; progress sits beside it while it runs. */
function cancelDownloadButton(): HTMLElement {
  const wrap = document.createElement("span");
  wrap.className = "model-download-controls";

  const progress = document.createElement("span");
  progress.className = "model-progress";
  progress.textContent = "0%";

  const button = document.createElement("button");
  button.type = "button";
  button.className = "pill-button model-cancel";
  button.dataset.cancelDownload = "true";
  button.textContent = "Cancel";
  button.setAttribute("aria-label", "Cancel download");

  wrap.append(progress, button);
  return wrap;
}

/** Waiting behind another download; Cancel takes it out of the line. */
function queuedDownloadControls(id: string, label: string): HTMLElement {
  const wrap = document.createElement("span");
  wrap.className = "model-download-controls";

  const state = document.createElement("span");
  state.className = "model-progress";
  state.textContent = "Queued";

  const button = document.createElement("button");
  button.type = "button";
  button.className = "pill-button model-cancel";
  button.dataset.cancelQueued = id;
  button.textContent = "Cancel";
  button.setAttribute("aria-label", `Remove ${label} from the download queue`);

  wrap.append(state, button);
  return wrap;
}

/**
 * One model: the numbers to choose on, and what it would take to have it.
 *
 * The row is not the button. Choosing a model and reading about it are
 * different acts, and a link inside a button is not a thing a browser will
 * render -- so the press target is a transparent layer over the whole row, and
 * everything visible sits on top of it and lets clicks through. The arrow out
 * to Hugging Face, the Download / Cancel controls, and delete are exceptions.
 *
 * A model whose weights are here is chosen by pressing the row. One whose
 * weights are not is fetched only by its Download button -- pressing the row
 * must not start a gigabyte transfer by accident.
 */
function modelRow(model: ModelStatus): HTMLElement {
  const ready = model.runtimeInstalled && model.weightsInstalled;
  const fetchable = !ready && model.downloadBytes !== null;
  const busy = downloading === model.id;
  const queued = !busy && isQueued(model.id);
  const size = model.downloadBytes === null ? "" : formatBytes(model.downloadBytes);

  // The numbers the choice is made on. A third line of prose is dropped: the
  // group heading and the figures already say what the model is for.
  const facts = [
    model.wer === null ? "" : `${model.wer.toFixed(1)}% errors`,
    size,
    `${formatMemory(model.memoryMb)} RAM`,
  ]
    .filter((part) => part !== "")
    .join(" · ");
  // Only when the app cannot fetch the weights: that command is the next act,
  // not a description.
  const aside = ready || fetchable ? "" : `Run ${model.setupCommand}`;

  const pick = document.createElement("button");
  pick.type = "button";
  pick.className = "model-pick";
  pick.dataset.model = model.id;
  if (ready) {
    pick.setAttribute("role", "radio");
    pick.setAttribute("aria-checked", String(model.selected));
    pick.setAttribute("aria-label", `${model.label} — ${facts}`);
  } else {
    // Nothing the row press does: Download has its own button, and a terminal
    // model needs a command typed elsewhere.
    pick.setAttribute("aria-disabled", "true");
    pick.setAttribute(
      "aria-label",
      fetchable ? `${model.label} — ${facts}` : `${model.label} — run ${model.setupCommand}`,
    );
  }

  const card = document.createElement("button");
  card.type = "button";
  card.className = "model-card";
  card.dataset.card = model.cardUrl;
  // The arrow a link out of the app is drawn with, sitting against the name it
  // belongs to rather than at the far end of the row.
  card.textContent = "↗";
  card.setAttribute("aria-label", `Open ${model.label} on Hugging Face`);
  card.title = `Open ${model.label} on Hugging Face`;

  const name = document.createElement("span");
  name.className = "model-name";
  const title = document.createElement("strong");
  title.textContent = model.label;
  name.append(title, card);

  const factLine = document.createElement("small");
  factLine.className = "model-facts";
  factLine.textContent = facts;
  if (model.wer !== null) {
    factLine.title = "Word error rate — lower is more accurate";
  }

  const body = document.createElement("span");
  body.className = "model-body";
  body.append(name, factLine);
  if (aside !== "") {
    const detail = document.createElement("small");
    detail.className = "model-detail";
    detail.textContent = aside;
    body.append(detail);
  }

  const row = document.createElement("div");
  row.className = "model-row";
  row.setAttribute("role", "presentation");
  // What the row is, in one word, so the stylesheet can say the rest: a model
  // that is not here reads dimmer than one that is.
  row.dataset.state = ready
    ? "here"
    : busy || queued
      ? "busy"
      : fetchable
        ? "download"
        : "terminal";
  row.append(pick, body);

  if (ready && model.selected) {
    const tag = document.createElement("span");
    tag.className = "model-tag";
    tag.dataset.ready = "true";
    tag.textContent = "In use";
    row.append(tag);
  }

  if (busy) {
    row.append(cancelDownloadButton());
  } else if (queued) {
    row.append(queuedDownloadControls(model.id, model.label));
  } else if (fetchable) {
    row.append(fetchButton(model.id, model.label, size));
  } else if (!ready) {
    const action = document.createElement("span");
    action.className = "model-action";
    action.append(icon("terminal", TERMINAL));
    action.title = `Run ${model.setupCommand}`;
    row.append(action);
  }

  // Installed slot (Remove on hover). weightsInstalled alone covers a runtime
  // that is still missing — Remove clears the cache; Download finishes setup.
  if (model.weightsInstalled && !busy) {
    row.append(installedControls(model.id, model.label, size));
  }

  return row;
}

/**
 * Frees the weight file, so a model that is no longer wanted is not occupying
 * a gigabyte. The list is rebuilt afterwards: the row's whole text depends on
 * whether the file is there now.
 */
async function deleteModel(id: SpeechModelId): Promise<void> {
  try {
    await host().deleteModel(id);
  } catch {
    // The failure already arrived as an error, or there was nothing to delete.
  } finally {
    await renderModels();
    await refreshModelInstalled();
  }
}

async function deletePolishModel(id: string): Promise<void> {
  try {
    await host().deletePolishModel(id);
  } catch {
    // Same as speech: the row rebuild is what says whether the file is gone.
  } finally {
    await renderPolishModels();
    renderAiStatus(await host().getAiStatus());
  }
}

/**
 * Fetches a model's weights, with the row saying how far it has got.
 *
 * One at a time, and the list is rebuilt afterwards either way: the row's whole
 * text depends on whether the file is there now.
 */
/**
 * Asks for a model, joining the queue if another is downloading.
 *
 * Resolves when this model's download ends, however it ends, so the wizard's
 * prefetch can still take its models one after another.
 *
 * `useWhenReady` is for the Models page's Download button: pressing it is
 * choosing the model, and making someone come back to select it once it
 * lands read as the download not having worked. It is skipped if another
 * model was picked in the meantime -- that is the later choice. The wizard's
 * background prefetch and the setup card do not pass it.
 */
function downloadModel(
  id: SpeechModelId,
  options: { useWhenReady?: boolean } = {},
): Promise<void> {
  const existing =
    activeDownload?.id === id ? activeDownload : downloadQueue.find((entry) => entry.id === id);
  if (existing) {
    // Asked again from the Models page after the wizard queued it on spec.
    if (options.useWhenReady && !existing.useWhenReady) {
      existing.useWhenReady = true;
      existing.selectedWhenAsked = settings.modelId;
    }
    return existing.finished;
  }

  let resolve = (): void => {};
  const finished = new Promise<void>((done) => {
    resolve = done;
  });
  downloadQueue.push({
    id,
    useWhenReady: options.useWhenReady ?? false,
    selectedWhenAsked: settings.modelId,
    finished,
    resolve,
  });
  void pumpDownloads();
  return finished;
}

let activeDownload: QueuedDownload | null = null;

function isQueued(id: string): boolean {
  return downloadQueue.some((entry) => entry.id === id);
}

/** Starts the next queued download when nothing is running. */
async function pumpDownloads(): Promise<void> {
  if (activeDownload) {
    // Still running: only the new "Queued" row needs drawing.
    await renderModels();
    return;
  }
  const next = downloadQueue.shift();
  if (!next) return;
  activeDownload = next;
  downloading = next.id;
  if (next.id === settings.modelId) speechPercent = 0;
  await renderModels();
  try {
    await host().downloadModel(next.id);
    if (
      next.useWhenReady &&
      settings.modelId === next.selectedWhenAsked &&
      settings.modelId !== next.id
    ) {
      // Not awaited, like a row click: loading the engine is the models
      // page's own progress, not the download's.
      void host().selectModel(next.id);
    }
  } catch {
    // Cancelled or failed: the event already said which, and the rebuild below
    // puts the Download button back.
  } finally {
    activeDownload = null;
    downloading = null;
    next.resolve();
    await renderModels();
    // The model is a setup step, so its arrival is what closes the last row of
    // the onboarding card.
    await refreshModelInstalled();
    void pumpDownloads();
  }
}

function cancelQueuedDownload(id: SpeechModelId): void {
  const entry = downloadQueue.find((queued) => queued.id === id);
  if (!entry) return;
  downloadQueue = downloadQueue.filter((queued) => queued !== entry);
  entry.resolve();
  void renderModels();
}

/**
 * Writes progress next to Cancel rather than rebuilding the list.
 *
 * A rebuild four times a second would ask the host for the whole catalogue
 * each time, and replace the button under the pointer that started it. The
 * facts line keeps size and RAM — the percent beside Cancel is enough.
 */
function showDownloadProgress(event: ModelEvent): void {
  // The onboarding card offers the same download without the models page ever
  // being opened, so it gets the same progress.
  const percent = Math.round((event.progress ?? 0) * 100);
  // The setup card and the wizard's download line wait on the selected
  // model; a queued neighbour's percentage would be about something else.
  const forSelected = event.modelId === settings.modelId;
  if (forSelected) speechPercent = percent;
  if (forSelected && wizardStep !== null) renderWizardDownloads();
  const step = forSelected
    ? element.onboardSteps.querySelector<HTMLElement>('[data-step="model"]')
    : null;
  const stepAction = step?.querySelector("button");
  if (stepAction) stepAction.textContent = `${percent}%`;
  const stepDetail = step?.querySelector("small");
  if (stepDetail) stepDetail.textContent = event.message;

  const pick = element.modelList.querySelector<HTMLElement>(
    `[data-model="${event.modelId}"]`,
  );
  const row = pick?.closest(".model-row");
  if (!row) return;
  const progress = row.querySelector<HTMLElement>(".model-progress");
  if (progress) {
    progress.textContent = `${percent}%`;
  }
}

/**
 * Asks whether there is a newer version, and says so either way.
 *
 * A check with no visible outcome reads as broken, which is why "up to date" is
 * a result rather than silence.
 */
async function checkForUpdate(): Promise<void> {
  try {
    await host().checkForUpdate();
  } catch {
    // Reported as an error event, which is what paints the button.
  }
}

/**
 * Painted here, before the host answers, so the press shows at once; then
 * installs the downloaded version.
 */
function restartToUpdate(): void {
  handleUpdateEvent({ stage: "installing", message: "Installing the update…" });
  void installUpdate();
}

/**
 * Installs the downloaded version. Does not return: the app relaunches into it.
 */
async function installUpdate(): Promise<void> {
  try {
    await host().installUpdate();
  } catch {
    // Reported as an error event, which is what paints the button.
  }
}

function setUpdateButton(
  label: string,
  options?: { busy?: boolean; install?: boolean },
): void {
  element.updateCheck.textContent = label;
  element.updateCheck.disabled = Boolean(options?.busy);
  element.updateCheck.setAttribute("aria-busy", options?.busy ? "true" : "false");
  element.updateCheck.classList.toggle("is-primary", Boolean(options?.install));
  updateAction = options?.install ? "install" : "check";
}

/**
 * The button carries the action; the line above it says what is happening.
 *
 * A label alone had to hold both, so the version and any error lived in a
 * tooltip, and "Update and Restart" followed by a fast relaunch looked like a
 * press that did nothing. The line sits on its own row, above the copyright,
 * so a long message cannot shove anything sideways.
 *
 * A found update downloads on its own; the button offers a restart only once
 * it has, so pressing it never starts a wait.
 */
function handleUpdateEvent(event: UpdateEvent): void {
  const failedWhile = lastUpdateStage;
  lastUpdateStage = event.stage;
  renderUpdatePill(event);
  renderTitlebarUpdate(event);
  const version = event.version ?? null;
  switch (event.stage) {
    case "checking":
      setUpdateButton("Checking…", { busy: true });
      setUpdateHint(null);
      return;
    case "current":
      setUpdateButton("Up to date");
      setUpdateHint(appVersion ? `Waveform ${appVersion} is the latest version.` : null);
      return;
    case "downloading": {
      const percent =
        event.progress !== undefined ? ` ${Math.round(event.progress * 100)}%` : "";
      setUpdateButton(`Downloading…${percent}`, { busy: true });
      setUpdateHint(event.message, version);
      return;
    }
    case "ready":
      setUpdateButton("Restart to Update", { install: true });
      setUpdateHint("Downloaded. Waveform restarts to install it.", version);
      return;
    case "installing":
      setUpdateButton("Installing…", { busy: true, install: true });
      setUpdateHint(event.message, version);
      return;
    case "installed":
      setUpdateButton("Restarting…", { busy: true, install: true });
      setUpdateHint(
        version
          ? `Waveform ${version} is installed. Restarting now.`
          : "Installed. Restarting now.",
        version,
      );
      return;
    case "error": {
      // Either way the press checks again, which downloads afresh: a failed
      // install has already dropped its bytes.
      const wasUpdating =
        failedWhile === "downloading" ||
        failedWhile === "ready" ||
        failedWhile === "installing";
      setUpdateButton(wasUpdating ? "Try Again" : "Check Again");
      setUpdateHint(event.message);
      return;
    }
    default: {
      const _exhaustive: never = event.stage;
      return _exhaustive;
    }
  }
}

/**
 * The sidebar's update pill: hidden until an update is downloaded, then the
 * version and the one action, then how far installing has got.
 *
 * A background download says nothing here. It is the About page's to report;
 * news of an update that cannot be applied yet is only a wait.
 */
function renderUpdatePill(event: UpdateEvent): void {
  const pill = element.updatePill;
  if (event.version) pill.dataset.version = event.version;
  const version = pill.dataset.version ?? "";
  switch (event.stage) {
    case "checking":
      return;
    case "current":
      pill.hidden = true;
      return;
    case "ready":
      pill.dataset.state = "ready";
      pill.title = "";
      element.updatePillTitle.textContent = version
        ? `Waveform ${version} is ready`
        : "Update ready";
      element.updatePillAction.textContent = "Restart to update";
      break;
    case "downloading":
      // Shown only for a restart that had to download first. A newer release
      // downloading behind one already offered leaves that offer alone.
      if (pill.hidden || pill.dataset.state !== "working") return;
      element.updatePillTitle.textContent = "Updating Waveform";
      element.updatePillAction.textContent =
        event.progress !== undefined
          ? `Downloading… ${Math.round(event.progress * 100)}%`
          : "Downloading…";
      break;
    case "installing":
      pill.dataset.state = "working";
      element.updatePillTitle.textContent = "Updating Waveform";
      element.updatePillAction.textContent = "Installing…";
      break;
    case "installed":
      pill.dataset.state = "working";
      element.updatePillTitle.textContent = "Updating Waveform";
      element.updatePillAction.textContent = "Restarting…";
      break;
    case "error":
      // A failed check is the About page's to report; only a failed install
      // belongs on a pill that offered to install.
      if (pill.hidden) return;
      pill.dataset.state = "error";
      element.updatePillTitle.textContent = "Update didn't finish";
      element.updatePillAction.textContent = "Try again";
      pill.title = event.message;
      break;
  }
  pill.hidden = false;
  pill.disabled = pill.dataset.state === "working";
  pill.setAttribute(
    "aria-label",
    `${element.updatePillTitle.textContent}. ${element.updatePillAction.textContent}`,
  );
}

/**
 * The title bar's corner button: there only while a downloaded update waits,
 * and while installing it, so a press is seen to land.
 */
function renderTitlebarUpdate(event: UpdateEvent): void {
  const button = element.titlebarUpdate;
  if (event.version) button.dataset.version = event.version;
  const version = button.dataset.version ?? "";
  switch (event.stage) {
    case "ready":
      element.titlebarUpdateLabel.textContent = "Restart to update";
      button.title = version ? `Waveform ${version} is ready` : "An update is ready";
      button.setAttribute(
        "aria-label",
        version ? `Restart to update to Waveform ${version}` : "Restart to update",
      );
      button.disabled = false;
      button.hidden = false;
      return;
    case "installing":
    case "installed":
      if (button.hidden) return;
      element.titlebarUpdateLabel.textContent =
        event.stage === "installing" ? "Installing…" : "Restarting…";
      button.disabled = true;
      return;
    case "checking":
    case "downloading":
      // A check or a newer download behind one already ready changes nothing
      // about the restart it offers.
      return;
    case "current":
    case "error":
      button.hidden = true;
      return;
  }
}

/** The status line above the button; `null` blanks it (its space stays). */
function setUpdateHint(message: string | null, notesFor: string | null = null): void {
  element.updateHintText.textContent = message ?? "";
  element.updateHint.title = message ?? "";
  updateNotesVersion = notesFor;
  element.updateNotes.hidden = notesFor === null;
}

/**
 * Says so after a relaunch into a new version.
 *
 * The restart is quick and the window comes back looking the same, so an
 * update that worked read as one that had not. The last version seen is a
 * per-machine convenience; when storage is unavailable nothing is said,
 * which is how it behaved before.
 */
function announceUpdateIfNew(): void {
  if (!appVersion) return;
  let previous: string | null = null;
  try {
    previous = localStorage.getItem("waveform.lastVersion");
    localStorage.setItem("waveform.lastVersion", appVersion);
  } catch {
    return;
  }
  if (!previous || previous === appVersion) return;
  if (tinyAsrOffer() === null) setTinyAsrOffer("pending");
  toggleSettings(true, "about");
  setUpdateButton("Up to date");
  setUpdateHint(`Updated to Waveform ${appVersion}.`, appVersion);
}

/**
 * The TinyASR offer's progress on this Mac: `pending` from the first update
 * that finds it unanswered, `done` once switched or dismissed, so it is made
 * once. Per machine, like the last version seen.
 */
const TINYASR_OFFER_KEY = "waveform.tinyasrOffer";

function tinyAsrOffer(): string | null {
  try {
    return localStorage.getItem(TINYASR_OFFER_KEY);
  } catch {
    return null;
  }
}

function setTinyAsrOffer(state: "pending" | "done"): void {
  try {
    localStorage.setItem(TINYASR_OFFER_KEY, state);
  } catch {
    // Without storage the banner would come back on every launch; hiding it
    // for this one is the best that can be done.
  }
}

/** True while the banner's own switch is downloading, so a render keeps its text. */
let tinyAsrSwitching = false;

/**
 * The banner at the top of the main window that offers TinyASR to someone
 * who updated while on another model.
 *
 * New installs already start on TinyASR; an update keeps the model someone
 * had, so this is how they hear of it. Shown only where a pack is the default
 * for the speech language, and only when it saves a real amount of memory:
 * Whisper Tiny to TinyASR is not worth a banner.
 */
async function renderTinyAsrOffer(): Promise<void> {
  const banner = element.tinyAsrOffer;
  if (tinyAsrOffer() !== "pending") {
    banner.hidden = true;
    return;
  }
  if (getSpeechModel(settings.modelId).engine === "tinyasr") {
    // Switched some other way, from the Models page or this banner.
    setTinyAsrOffer("done");
    banner.hidden = true;
    return;
  }
  const pack = tinyAsrOfferFor(settings.modelId, settings.speechLanguage);
  if (!pack) {
    banner.hidden = true;
    return;
  }
  const catalog = await host().getModelCatalog().catch(() => []);
  const current = catalog.find((model) => model.id === settings.modelId);
  const offer = catalog.find((model) => model.id === pack);
  if (!current || !offer || current.memoryMb - offer.memoryMb < 100) {
    banner.hidden = true;
    return;
  }
  if (!tinyAsrSwitching) {
    const size =
      !offer.weightsInstalled && offer.downloadBytes !== null
        ? ` It is a ${formatBytes(offer.downloadBytes)} download.`
        : "";
    element.tinyAsrOfferDetail.textContent =
      `It uses about ${offer.memoryMb} MB of memory, against about ${current.memoryMb} MB ` +
      `for ${current.label}, but it can make a few more mistakes.${size} ` +
      `${current.label} stays on this Mac, so you can switch back on the Models page.`;
  }
  banner.hidden = false;
}

/**
 * Fetches the offered pack if it is not here yet, then switches to it. The
 * old model's weights stay on the disk.
 */
async function switchToTinyAsr(): Promise<void> {
  const pack = tinyAsrOfferFor(settings.modelId, settings.speechLanguage);
  if (!pack || tinyAsrSwitching) return;
  tinyAsrSwitching = true;
  element.tinyAsrOfferSwitch.disabled = true;
  element.tinyAsrOfferDismiss.disabled = true;
  element.tinyAsrOfferSwitch.textContent = "Downloading…";
  try {
    const before = await host().getModelCatalog().catch(() => []);
    const entry = before.find((model) => model.id === pack);
    if (entry?.runtimeInstalled && entry.weightsInstalled) {
      await host().selectModel(pack);
    } else {
      // Selects the pack once it lands, unless another model was picked meanwhile.
      await downloadModel(pack, { useWhenReady: true });
      const after = await host().getModelCatalog().catch(() => []);
      const landed = after.find((model) => model.id === pack);
      if (!landed?.weightsInstalled) throw new Error("download did not finish");
    }
    setTinyAsrOffer("done");
    element.tinyAsrOffer.hidden = true;
  } catch {
    element.tinyAsrOfferSwitch.textContent = "Try Again";
    element.tinyAsrOfferDetail.textContent =
      "TinyASR didn't download. Check your connection and try again.";
  } finally {
    tinyAsrSwitching = false;
    element.tinyAsrOfferSwitch.disabled = false;
    element.tinyAsrOfferDismiss.disabled = false;
    if (element.tinyAsrOfferSwitch.textContent === "Downloading…") {
      element.tinyAsrOfferSwitch.textContent = "Switch to TinyASR";
    }
  }
}

/**
 * A download's size, in the unit someone would say it in.
 *
 * Whisper Medium is "1.5 GB", not "1534 MB": past a thousand the megabytes
 * stop being a size and start being a number to read.
 */
function formatBytes(bytes: number): string {
  const megabytes = bytes / 1_000_000;
  return megabytes >= 1_000
    ? `${(megabytes / 1_000).toFixed(1)} GB`
    : `${Math.round(megabytes)} MB`;
}

function renderLanguageSelect(): void {
  if (element.speechLanguage.options.length === 0) {
    element.speechLanguage.append(
      ...SPEECH_LANGUAGES.map(({ code, label }) => new Option(label, code)),
    );
  }
  element.speechLanguage.value = settings.speechLanguage;

  const model = getSpeechModel(settings.modelId);
  const packLanguages = "languages" in model ? model.languages : undefined;
  const heard = engineHearsLanguage(model.engine, settings.speechLanguage, packLanguages);
  const wanted = speechLanguageLabel(settings.speechLanguage);
  element.speechLanguageNote.hidden = heard;
  element.speechLanguageNote.textContent = heard
    ? ""
    : packLanguages
      ? `${model.label} only knows the languages in its name. For ${wanted}, use another TinyASR pack, Whisper Large v3 Turbo or Qwen3-ASR.`
      : `${model.label} only knows European languages. For ${wanted}, use Whisper Large v3 Turbo or Qwen3-ASR.`;
}

function resolveSetupStep(id: string): void {
  if (id === "model") {
    void downloadModel(settings.modelId);
    return;
  }
  if (id === "polish-model") {
    void downloadPolishModel(settings.localModelId).then(refreshModelInstalled);
    return;
  }
  if (id === "microphone") {
    // Same path as opening Dictation: getUserMedia shows the allow prompt.
    // If macOS already refused, only System Settings can flip it back on.
    void refreshMicrophones(true).then((ok) => {
      if (!ok) {
        void host().openPrivacySettings("microphone");
        return;
      }
      // Granted through the WKWebView prompt, which the host did not see. Ask
      // for the status rather than waiting for something to volunteer it.
      void host()
        .getHotkeyStatus()
        .then((status) => {
          hotkeyStatus = status;
          renderHotkeyStatus();
        })
        .catch(() => {});
    });
    return;
  }
  if (id !== "accessibility" && id !== "input-monitoring") return;
  if (isScopeGranted(id)) return;
  void host().requestHotkeyPermission(id);
  void host().openPrivacySettings(id);
}

function renderHotkeyStatus(): void {
  // The shortcut card names the binding, and it is rendered from here rather
  // than from anything that could describe a different one.
  renderShortcutCard();
  renderSetup();
  renderOnboard();
}

function isScopeGranted(scope: "accessibility" | "input-monitoring"): boolean {
  if (!hotkeyStatus) return false;
  return scope === "accessibility"
    ? hotkeyStatus.accessibility
    : hotkeyStatus.inputMonitoring;
}

/**
 * The list's resting state, which is the app's only real onboarding.
 *
 * Someone who has never dictated needs to be told what to do; someone who has
 * done it a hundred times needs the panel to be quiet.
 */
function renderEmptyState(): void {
  const outstanding = setupSteps().filter((step) => !step.done);
  const shortcut = getHotkeyBinding(settings.hotkeyId);
  const glyph = shortcut ? hotkeyKeycap(shortcut) : "your shortcut";
  const firstRun = lifetimeSessions === 0;

  // The onboarding card is already saying what to do, at length. A second
  // paragraph under it saying the same thing more vaguely is the page talking
  // over itself.
  element.emptyState.hidden = outstanding.length > 0 || !setupKnown;
  if (element.emptyState.hidden) return;

  element.starter.hidden = !firstRun;
  element.starterKey.textContent = glyph;

  if (firstRun) {
    element.emptyHeadline.textContent = "You're set. Try it once.";
    element.emptyHint.textContent =
      "Dictation works in any app. Here is the whole thing:";
    return;
  }

  element.emptyHeadline.textContent = "Your words will land here.";
  element.emptyHint.textContent = `Hold ${glyph} anywhere in ${OS_NAME} and speak. Release to transcribe, or tap twice to keep listening.`;
}

/** The setup checklist above the list, until dictation works. */
function renderOnboard(): void {
  const outstanding = setupSteps().filter((step) => !step.done);
  // Until the host has answered, nothing is known to be missing yet, so the
  // card stays hidden rather than guessing.
  const known = setupKnown && hotkeyStatus !== null;
  element.onboard.hidden = !known || outstanding.length === 0;
}

function renderStats(stats: AppStats): void {
  lifetimeSessions = stats.sessions;
  element.statWords.textContent = stats.words.toLocaleString();
  renderEmptyState();
}


function formatMemory(megabytes: number): string {
  return megabytes >= 1024 ? `${(megabytes / 1024).toFixed(1)} GB` : `${megabytes} MB`;
}

function handleModelEvent(event: ModelEvent): void {
  // A download runs for whichever row was pressed, which is not necessarily
  // the selected model, so this cannot be filtered by selection: the progress
  // would go on the floor for every model but one.
  if (event.stage === "downloading") {
    showDownloadProgress(event);
    return;
  }
  if (event.modelId !== settings.modelId) {
    // Nothing about the running engine changed; a failed download for another
    // model is reported where it was started.
    return;
  }

  if (event.stage === "ready") {
    modelReady = true;
    modelLoading = false;
  } else if (event.stage === "error") {
    modelReady = false;
    modelLoading = false;
  } else if (event.stage === "idle") {
    // Not loaded, and not loading either: the engine waits for a first
    // session, so this must not read as work in progress.
    modelReady = false;
    modelLoading = false;
  } else {
    modelLoading = true;
  }

  renderOnboard();
}

function handleDictationUpdate(update: DictationUpdate): void {
  // The pill outside the app is the listening indicator, and it is the one you
  // can actually see while dictating into another window. Mirroring its state
  // in here gave two things to watch that could disagree, so the sidebar
  // carries only the engine: which model, ready or not, and anything that
  // went wrong.
  const { status } = update;
  const retryable = status.state === "error" && Boolean(status.canRetry);
  const nextRetry = retryable
    ? { message: status.message ?? "Transcription failed." }
    : null;
  const retryChanged =
    (pendingRetry?.message ?? null) !== (nextRetry?.message ?? null) ||
    Boolean(pendingRetry) !== Boolean(nextRetry);
  pendingRetry = nextRetry;
  if (retryChanged) renderHistory();
  notePracticeState(status.state);

}

/** The shortcut is the way in, so the sidebar says which one to hold. */
function renderShortcutCard(): void {
  const hint = element.shortcutHint;
  hint.replaceChildren();

  // Nothing to hold yet. The card told a new install to hold a key that could
  // not have worked, beside a panel explaining why not.
  hint.hidden = setupSteps().some((step) => !step.done);
  if (hint.hidden) return;

  // With no button on the page, an unusable shortcut would leave no way in at
  // all, so say which one it is instead of repeating the instruction.
  const binding = getHotkeyBinding(settings.hotkeyId);
  if (!binding || hotkeyStatus?.supported === false) {
    hint.append(text("Choose a shortcut in Settings to start dictating."));
    return;
  }

  hint.append(
    text("Hold "),
    key(hotkeyKeycap(binding)),
    text(` anywhere in ${OS_NAME} to dictate, or tap twice to keep listening.`),
  );
}

function text(value: string): Text {
  return document.createTextNode(value);
}

function key(glyph: string): HTMLElement {
  const element = document.createElement("kbd");
  element.textContent = glyph;
  return element;
}

/** Renders the saved dictations, newest first, grouped by the day they landed. */
function renderHistory(): void {
  // Its row is about to be replaced; a menu left floating would act on nothing.
  closeEntryMenu();
  const matches =
    query === ""
      ? entries
      : entries.filter((entry) => entryMatches(entry, query));

  // The card stays in the tree; renderOnboard decides whether it is showing.
  element.history.replaceChildren(element.onboard);
  element.history.classList.toggle("is-empty", matches.length === 0 && !pendingRetry);

  if (pendingRetry) element.history.append(renderRetryCard(pendingRetry.message));

  if (matches.length === 0 && query !== "") {
    const note = document.createElement("p");
    note.className = "no-matches";
    note.textContent = `Nothing matches \u201c${query}\u201d.`;
    element.history.append(note);
  } else if (matches.length === 0) {
    // renderEmptyState decides whether it is shown: during setup the
    // onboarding card is already saying all of this.
    element.history.append(element.emptyState);
    renderEmptyState();
  } else {
    for (const day of groupByDay(matches)) element.history.append(renderDay(day));
  }

  element.dictateNote.textContent = describeCount(matches.length);
}

/**
 * Offered while the overlay still holds the failed clips, so Retry does not
 * require speaking again or digging through a log.
 */
function renderRetryCard(message: string): HTMLElement {
  const card = document.createElement("section");
  card.className = "retry-card";

  const title = document.createElement("h2");
  title.className = "retry-title";
  title.textContent = "Dictation failed";

  const body = document.createElement("p");
  body.className = "retry-message";
  body.textContent = message;

  const actions = document.createElement("div");
  actions.className = "retry-actions";

  const dismiss = document.createElement("button");
  dismiss.type = "button";
  dismiss.className = "pill-button";
  dismiss.textContent = "Dismiss";
  dismiss.addEventListener("click", () => {
    void host().dismissDictationRetry();
  });

  const retry = document.createElement("button");
  retry.type = "button";
  retry.className = "pill-button is-primary";
  retry.textContent = "Retry";
  retry.addEventListener("click", () => {
    void host().retryDictation();
  });

  actions.append(dismiss, retry);
  card.append(title, body, actions);
  return card;
}

function describeCount(matched: number): string {
  if (entries.length === 0) return "";
  if (query !== "") return `${matched.toLocaleString()} of ${entries.length.toLocaleString()}`;
  return `${entries.length.toLocaleString()} ${entries.length === 1 ? "dictation" : "dictations"}`;
}

/** Consecutive runs, not a map: the list is already ordered by time. */
function groupByDay(list: SavedDictation[]): SavedDictation[][] {
  const days: SavedDictation[][] = [];
  let key = "";
  let current: SavedDictation[] = [];
  for (const entry of list) {
    const day = new Date(entry.createdAt).toDateString();
    if (day !== key) {
      current = [];
      days.push(current);
      key = day;
    }
    current.push(entry);
  }
  return days;
}

function renderDay(day: SavedDictation[]): HTMLElement {
  const section = document.createElement("section");
  section.className = "day";

  const label = document.createElement("h2");
  label.className = "day-label";
  label.textContent = formatDay(day[0]?.createdAt ?? Date.now());

  const card = document.createElement("div");
  card.className = "entry-card";
  for (const entry of day) card.append(renderEntry(entry));

  section.append(label, card);
  return section;
}

/**
 * Whether a search hits an entry. The words as spoken count as well as the
 * polished ones: what someone remembers saying is not always what polish
 * left on the page.
 */
function entryMatches(entry: SavedDictation, query: string): boolean {
  const needle = query.toLowerCase();
  if (entry.text.toLowerCase().includes(needle)) return true;
  return Boolean(entry.transcribedText?.toLowerCase().includes(needle));
}

/** Which models made an entry, for the tooltip on its time. */
function entryProvenance(entry: SavedDictation): string {
  const parts: string[] = [];
  if (entry.speechModel && entry.speechModel !== "unknown") {
    parts.push(`Transcribed by ${entry.speechModel}`);
  }
  if (entry.polishModel) parts.push(`Polished by ${entry.polishModel}`);
  return parts.join("\n");
}

function renderEntry(entry: SavedDictation): HTMLElement {
  const article = document.createElement("article");
  const isActive = playback?.id === entry.id;
  article.className = [
    entry.id === freshId ? "entry is-fresh" : "entry",
    isActive ? "is-playing" : "",
  ]
    .filter(Boolean)
    .join(" ");

  const time = document.createElement("span");
  time.className = "entry-time";
  time.textContent = formatTime(entry.createdAt);
  time.title = [new Date(entry.createdAt).toLocaleString(), entryProvenance(entry)]
    .filter(Boolean)
    .join("\n");

  const text = document.createElement("p");
  text.className = "entry-text";
  text.textContent = entry.text;

  const actions = document.createElement("span");
  actions.className = "entry-actions";
  let play: HTMLButtonElement | null = null;
  if (entry.hasAudio) {
    const playing = Boolean(isActive && playback && !playback.audio.paused);
    const button = iconButton(
      playing ? "Pause audio" : "Play audio",
      playing ? PAUSE_ICON : PLAY_ICON,
      `is-play${playing ? " is-playing" : ""}`,
      () => {
        void togglePlayback(entry.id, button);
      },
    );
    button.dataset.playId = entry.id;
    if (isActive) playback!.button = button;
    actions.append(button);
    play = button;
  }
  // Play and Copy are the everyday actions and stay on the row; the rest
  // (one of them destructive) wait behind the menu.
  const more = entryMenuButton(entry, text);
  actions.append(
    iconButton("Copy", COPY_ICON, "", () => {
      void navigator.clipboard.writeText(entry.text);
    }),
    more,
  );

  // Right-click opens everything the row offers in one menu at the pointer:
  // Play and Copy from the row, then what waits behind the ⋯ button.
  onRowContextMenu(article, (event) => {
    const items: EntryMenuItem[] = [];
    if (play) {
      const button = play;
      const playing = playback?.id === entry.id && !playback.audio.paused;
      items.push({
        label: playing ? "Pause audio" : "Play audio",
        icon: playing ? PAUSE_ICON : PLAY_ICON,
        onSelect: () => void togglePlayback(entry.id, button),
      });
    }
    items.push({
      label: "Copy transcript",
      icon: COPY_ICON,
      onSelect: () => void navigator.clipboard.writeText(entry.text),
    });
    openEntryMenu(more, [...items, ...entryMenuItems(entry, more, text)], {
      x: event.clientX,
      y: event.clientY,
    });
  });

  article.append(time, text, actions);
  return article;
}

interface EntryMenuItem {
  label: string;
  icon: string;
  danger?: boolean;
  onSelect: () => void;
}

/** The one open row menu: opening another, or clicking away, closes it. */
let entryMenu: { trigger: HTMLButtonElement; close: () => void } | null = null;

function entryMenuButton(entry: SavedDictation, text: HTMLElement): HTMLButtonElement {
  const trigger = iconButton("More actions", MORE_ICON, "is-more", () => {
    if (entryMenu?.trigger === trigger) {
      closeEntryMenu();
      return;
    }
    openEntryMenu(trigger, entryMenuItems(entry, trigger, text));
  });
  trigger.setAttribute("aria-haspopup", "menu");
  trigger.setAttribute("aria-expanded", "false");
  return trigger;
}

function entryMenuItems(
  entry: SavedDictation,
  trigger: HTMLButtonElement,
  text: HTMLElement,
): EntryMenuItem[] {
  const items: EntryMenuItem[] = [];
  if (entry.hasAudio) {
    items.push({
      label: "Retry transcript",
      icon: RETRY_ICON,
      // The trigger shows the busy state: the menu is gone by then.
      onSelect: () => void retryHistoryTranscription(entry, trigger, text),
    });
  }
  // Polish rewrote this one; the words as spoken are still worth having.
  if (entry.polishedText && entry.transcribedText) {
    const original = entry.transcribedText;
    items.push({
      label: "Copy original transcript",
      icon: COPY_ICON,
      onSelect: () => void navigator.clipboard.writeText(original),
    });
  }
  items.push({
    label: "Delete transcript",
    icon: TRASH_ICON,
    danger: true,
    onSelect: () => deleteEntry(entry),
  });
  if (entry.hasAudio) {
    items.push({
      label: "Save audio",
      icon: SAVE_AUDIO_ICON,
      onSelect: () => void saveEntryAudio(entry),
    });
  }
  return items;
}

/**
 * Floats the menu on the body, beside its trigger, or at `at` when it was
 * opened by a right-click.
 *
 * Inside the row it would be clipped by the day card's rounded corners, and
 * the last row of the list has no room below it, so it flips above.
 */
function openEntryMenu(
  trigger: HTMLButtonElement,
  items: EntryMenuItem[],
  at?: { x: number; y: number },
): void {
  closeEntryMenu();
  const menu = document.createElement("div");
  menu.className = "entry-menu";
  menu.setAttribute("role", "menu");
  const buttons = items.map((item) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = item.danger ? "entry-menu-item is-danger" : "entry-menu-item";
    button.setAttribute("role", "menuitem");
    button.innerHTML = iconSvg(item.icon);
    const label = document.createElement("span");
    label.textContent = item.label;
    button.append(label);
    button.addEventListener("click", () => {
      closeEntryMenu();
      item.onSelect();
    });
    return button;
  });
  menu.append(...buttons);
  document.body.append(menu);

  const margin = 8;
  let top: number;
  let left: number;
  if (at) {
    // Down and right of the pointer, flipped where the window runs out.
    top = at.y + menu.offsetHeight > window.innerHeight - margin ? at.y - menu.offsetHeight : at.y;
    left = at.x + menu.offsetWidth > window.innerWidth - margin ? at.x - menu.offsetWidth : at.x;
  } else {
    const anchor = trigger.getBoundingClientRect();
    const gap = 6;
    const below = anchor.bottom + gap;
    top =
      below + menu.offsetHeight > window.innerHeight - margin
        ? anchor.top - gap - menu.offsetHeight
        : below;
    left = Math.min(anchor.right - menu.offsetWidth, window.innerWidth - menu.offsetWidth - margin);
  }
  menu.style.top = `${Math.max(margin, top)}px`;
  menu.style.left = `${Math.max(margin, left)}px`;

  const row = trigger.closest(".entry");
  trigger.setAttribute("aria-expanded", "true");
  row?.classList.add("is-menu-open");
  buttons[0]?.focus();

  const onPointer = (event: PointerEvent): void => {
    const target = event.target as Node;
    if (!menu.contains(target) && !trigger.contains(target)) closeEntryMenu();
  };
  // Captured, so Escape closes this menu and not Settings behind it.
  const onKey = (event: KeyboardEvent): void => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeEntryMenu();
      trigger.focus();
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const current = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const step = event.key === "ArrowDown" ? 1 : -1;
    buttons[(current + step + buttons.length) % buttons.length]?.focus();
  };
  // A floating menu left behind by a scroll points at the wrong row.
  const onMove = (): void => closeEntryMenu();

  document.addEventListener("pointerdown", onPointer, true);
  document.addEventListener("keydown", onKey, true);
  document.addEventListener("scroll", onMove, true);
  window.addEventListener("resize", onMove);
  window.addEventListener("blur", onMove);

  entryMenu = {
    trigger,
    close: () => {
      document.removeEventListener("pointerdown", onPointer, true);
      document.removeEventListener("keydown", onKey, true);
      document.removeEventListener("scroll", onMove, true);
      window.removeEventListener("resize", onMove);
      window.removeEventListener("blur", onMove);
      menu.remove();
      trigger.setAttribute("aria-expanded", "false");
      row?.classList.remove("is-menu-open");
    },
  };
}

function closeEntryMenu(): void {
  const current = entryMenu;
  entryMenu = null;
  current?.close();
}

function deleteEntry(entry: SavedDictation): void {
  if (playback?.id === entry.id) stopPlayback();
  void host().deleteDictation(entry.id).then((next) => {
    entries = next;
    freshId = null;
    renderHistory();
  });
}

async function saveEntryAudio(entry: SavedDictation): Promise<void> {
  try {
    const path = await host().saveDictationAudio(entry.id, audioFileName(entry.createdAt));
    showToast(`Saved ${path.split("/").pop() ?? "the audio"} to Downloads`);
  } catch (error) {
    showToast(error instanceof Error ? error.message : String(error), { tone: "error" });
  }
}

/** Named the way macOS names a screenshot, so a folder of them sorts by time. */
function audioFileName(createdAt: number): string {
  const date = new Date(createdAt);
  const pad = (value: number): string => String(value).padStart(2, "0");
  return (
    `Waveform ${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ` +
    `at ${pad(date.getHours())}.${pad(date.getMinutes())}.${pad(date.getSeconds())}`
  );
}

/**
 * Runs the speech engine again on a saved recording and updates that row.
 */
// --- The dictionary ------------------------------------------------------------

let dictionary: DictionaryTerm[] = [];

/** The macOS account's name, offered as the first term; fetched once. */
let suggestedName: string | null = null;

function bindDictionary(): void {
  // One field finds and adds: typing narrows the list, and Return adds what
  // is typed unless it is already there.
  element.dictionaryAdd.addEventListener("submit", (event) => {
    event.preventDefault();
    if (dictionaryHas(element.dictionaryText.value)) return;
    void addDictionaryTerms(element.dictionaryText.value);
  });
  element.dictionaryText.addEventListener("input", renderDictionary);
  element.dictionaryText.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && element.dictionaryText.value !== "") {
      event.stopPropagation();
      element.dictionaryText.value = "";
      renderDictionary();
    }
  });
  void host()
    .meetingRecorderStatus()
    .then((status) => {
      suggestedName = status.localName && status.localName !== "Me" ? status.localName : null;
      renderDictionary();
    })
    .catch(() => {});
  bindGroup("#dictionary-learning [data-learning]", (button) => {
    const value = button.dataset.learning;
    if (value === "on" || value === "off") void patchSettings({ dictionaryLearning: value });
  });
  // A word fixed where a dictation landed, now a term: say so, with a way back.
  host().onDictionaryLearned((terms) => {
    const names = terms.map((term) => term.text).join(", ");
    showToast(`Added ${names} to the dictionary.`, {
      action: {
        label: "Undo",
        run: () => {
          void Promise.all(terms.map((term) => host().removeDictionaryTerm(term.id)))
            .then(() => host().getDictionary())
            .then((next) => {
              dictionary = next;
              renderDictionary();
              showToast(`Removed ${names}.`);
            })
            .catch((error: unknown) => {
              showToast(error instanceof Error ? error.message : String(error), { tone: "error" });
            });
        },
      },
    });
  });
}

/** Whether a pasted list rather than one term: it is added, not searched for. */
function isTermList(text: string): boolean {
  return text.includes(",") || text.includes("\n") || text.includes(";");
}

/** Whether the dictionary already holds this spelling, ignoring case. */
function dictionaryHas(raw: string): boolean {
  const text = raw.trim().toLowerCase();
  return text !== "" && dictionary.some((term) => term.text.toLowerCase() === text);
}

function renderDictionary(): void {
  const typed = element.dictionaryText.value.trim();
  const list = isTermList(typed);
  const query = list ? "" : typed.toLowerCase();
  const shown = query
    ? dictionary.filter(
        (term) =>
          term.text.toLowerCase().includes(query) ||
          term.heardAs.some((variant) => variant.toLowerCase().includes(query)),
      )
    : dictionary;

  const empty = dictionary.length === 0;
  // The explanation is for someone with nothing yet; once there is a list,
  // the field alone says what it is for.
  element.dictionaryIntro.hidden = !empty;
  element.dictionaryCount.textContent = empty ? "" : dictionary.length.toLocaleString();
  element.dictionaryList.hidden = shown.length === 0;
  element.dictionaryEmpty.hidden = !(dictionary.length > 0 && shown.length === 0);
  element.dictionaryEmpty.textContent = `No term matches “${typed}”. Press Return to add it.`;

  const exists = dictionaryHas(typed);
  const count = list ? typed.split(/[,;\n]/).filter((part) => part.trim()).length : 0;
  element.dictionaryAddButton.disabled = exists;
  element.dictionaryAddButton.textContent = exists ? "Added" : count > 1 ? `Add ${count}` : "Add";

  // One-click starts: the account's name, and the words people most often
  // need spelled right.
  if (empty) {
    element.dictionarySuggest.replaceChildren("Start with");
    const starts = [suggestedName, "your company", "a product you work on"].filter(
      (value): value is string => Boolean(value),
    );
    for (const start of starts) {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = "dictionary-chip";
      chip.textContent = start === suggestedName ? start : start;
      if (start === suggestedName) {
        chip.addEventListener("click", () => void addDictionaryTerms(start));
      } else {
        chip.addEventListener("click", () => {
          element.dictionaryText.placeholder = `Type ${start}, then press Add`;
          element.dictionaryText.focus();
        });
      }
      element.dictionarySuggest.append(chip);
    }
  }

  element.dictionaryList.replaceChildren(...shown.map(renderDictionaryTerm));
}

/** Adds one term, or every term in a pasted list. */
async function addDictionaryTerms(raw: string): Promise<void> {
  const text = raw.trim();
  if (!text) return;
  try {
    dictionary =
      isTermList(text)
        ? await host().importDictionary(text)
        : await host().addDictionaryTerm(text, [], false);
    element.dictionaryText.value = "";
    renderDictionary();
    element.dictionaryText.focus();
    showToast(text.includes(",") ? "Added to the dictionary." : `Added ${text}.`);
  } catch (error) {
    showToast(error instanceof Error ? error.message : String(error), { tone: "error" });
  }
}

/** Saves a term's spelling and mis-hearings as edited in its row. */
async function saveDictionaryTerm(term: DictionaryTerm, text: string, heardAs: string[]): Promise<void> {
  try {
    dictionary = await host().updateDictionaryTerm(term.id, text, heardAs);
    renderDictionary();
  } catch (error) {
    showToast(error instanceof Error ? error.message : String(error), { tone: "error" });
    renderDictionary();
  }
}

function renderDictionaryTerm(term: DictionaryTerm): HTMLLIElement {
  const item = document.createElement("li");
  item.className = "dictionary-term";

  // The spelling, editable in place: click, type, Enter.
  const name = document.createElement("input");
  name.className = "dictionary-term-text";
  name.value = term.text;
  name.setAttribute("aria-label", "Term");
  name.spellcheck = false;
  // A learned term says so in its tooltip rather than in a column.
  name.title =
    term.source === "learned"
      ? "Learned from a correction you made. Click to edit the spelling."
      : "Click to edit the spelling";
  name.addEventListener("change", () => {
    const text = name.value.trim();
    if (!text || text === term.text) {
      name.value = term.text;
      return;
    }
    void saveDictionaryTerm(term, text, term.heardAs);
  });
  name.addEventListener("keydown", (event) => {
    if (event.key === "Enter") name.blur();
    if (event.key === "Escape") {
      name.value = term.text;
      name.blur();
    }
  });


  const remove = iconButton("Remove term", TRASH_ICON, "is-danger", () => {
    void host()
      .removeDictionaryTerm(term.id)
      .then((next) => {
        dictionary = next;
        renderDictionary();
        showToast(`Removed ${term.text}.`);
      })
      .catch((error: unknown) => {
        showToast(error instanceof Error ? error.message : String(error), { tone: "error" });
      });
  });

  item.append(name, remove);
  return item;
}

async function retryHistoryTranscription(
  entry: SavedDictation,
  button: HTMLButtonElement,
  textNode: HTMLElement,
): Promise<void> {
  if (button.disabled) return;
  button.disabled = true;
  button.classList.add("is-busy");
  showToast("Retrying transcription…");
  try {
    const bytes = await host().getDictationAudio(entry.id);
    const { text } = await host().transcribe(bytes);
    const trimmed = text.trim();
    if (!trimmed) {
      showToast("No words found in that recording.");
      return;
    }
    entries = await host().updateDictation(entry.id, trimmed);
    freshId = entry.id;
    entry.text = trimmed;
    textNode.textContent = trimmed;
    showToast("Transcription updated");
  } catch (error) {
    showToast(error instanceof Error ? error.message : String(error), { tone: "error" });
  } finally {
    button.disabled = false;
    button.classList.remove("is-busy");
  }
}

/**
 * Plays or pauses a saved recording without rebuilding the list.
 *
 * Clips are stored at the level the speech engine wants, which is quiet for
 * listening. Peak-normalising on the way out keeps the beginning audible
 * without changing what was sent to the model.
 */
async function togglePlayback(id: string, button: HTMLButtonElement): Promise<void> {
  if (playback?.id === id) {
    if (playback.audio.paused) {
      await playback.audio.play();
      setPlaybackButton(button, true);
      button.closest(".entry")?.classList.add("is-playing");
    } else {
      playback.audio.pause();
      setPlaybackButton(button, false);
    }
    return;
  }

  stopPlayback();
  try {
    const bytes = await host().getDictationAudio(id);
    const copy = new Uint8Array(bytes);
    const decoded = await decodeAudioPeak(copy);
    const blob = new Blob([copy], { type: "audio/wav" });
    const url = URL.createObjectURL(blob);
    const audio = new Audio(url);
    const context = new AudioContext();
    const source = context.createMediaElementSource(audio);
    const gain = context.createGain();
    gain.gain.value = decoded;
    source.connect(gain);
    gain.connect(context.destination);
    playback = { id, audio, context, url, button };
    audio.addEventListener("ended", () => {
      if (playback?.id === id) {
        setPlaybackButton(button, false);
        button.closest(".entry")?.classList.remove("is-playing");
        stopPlayback();
      }
    });
    button.closest(".entry")?.classList.add("is-playing");
    setPlaybackButton(button, true);
    await audio.play();
  } catch (error) {
    stopPlayback();
    setPlaybackButton(button, false);
    showToast(error instanceof Error ? error.message : String(error), { tone: "error" });
  }
}

/** Peak-normalise gain for a WAV, without holding the decoded buffer. */
async function decodeAudioPeak(bytes: Uint8Array): Promise<number> {
  const context = new AudioContext();
  try {
    const copy = new Uint8Array(bytes);
    const buffer = await context.decodeAudioData(copy.buffer);
    return listeningGain(buffer);
  } finally {
    void context.close();
  }
}

/** Lift a quiet ASR clip to a comfortable listening level without clipping. */
function listeningGain(buffer: AudioBuffer): number {
  let peak = 0;
  for (let channel = 0; channel < buffer.numberOfChannels; channel += 1) {
    const data = buffer.getChannelData(channel);
    for (let index = 0; index < data.length; index += 1) {
      peak = Math.max(peak, Math.abs(data[index] ?? 0));
    }
  }
  if (peak < 0.001) return 1;
  return Math.min(8, 0.85 / peak);
}

function setPlaybackButton(button: HTMLButtonElement, playing: boolean): void {
  const label = playing ? "Pause audio" : "Play audio";
  button.title = label;
  button.setAttribute("aria-label", label);
  button.classList.toggle("is-playing", playing);
  button.innerHTML =
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
    `stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${
      playing ? PAUSE_ICON : PLAY_ICON
    }</svg>`;
}

function stopPlayback(): void {
  const current = playback;
  playback = null;
  if (!current) return;
  current.button.closest(".entry")?.classList.remove("is-playing");
  setPlaybackButton(current.button, false);
  current.audio.pause();
  current.audio.removeAttribute("src");
  current.audio.load();
  void current.context.close();
  URL.revokeObjectURL(current.url);
}

function iconButton(
  label: string,
  path: string,
  modifier: string,
  onClick: () => void,
): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = `entry-action ${modifier}`.trim();
  button.title = label;
  button.setAttribute("aria-label", label);
  button.innerHTML = iconSvg(path);
  button.addEventListener("click", () => {
    onClick();
    if (label === "Copy") {
      button.classList.add("is-done");
      setTimeout(() => button.classList.remove("is-done"), 900);
    }
  });
  return button;
}

/* Lucide outline glyphs, matching Copy and Delete. */
const PLAY_ICON =
  '<path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z" />';
const PAUSE_ICON =
  '<rect x="14" y="3" width="5" height="18" rx="1" />' +
  '<rect x="5" y="3" width="5" height="18" rx="1" />';
const RETRY_ICON =
  '<path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8" />' +
  '<path d="M21 3v5h-5" />';
const MORE_ICON =
  '<circle cx="12" cy="12" r="1" /><circle cx="12" cy="5" r="1" /><circle cx="12" cy="19" r="1" />';
const SAVE_AUDIO_ICON =
  '<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z" />' +
  '<path d="M14 2v5a1 1 0 0 0 1 1h5" /><path d="M12 18v-6" /><path d="m9 15 3 3 3-3" />';

/** A Lucide glyph at the stroke the rest of the interface uses. */
function iconSvg(path: string): string {
  return (
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
    `stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${path}</svg>`
  );
}
const COPY_ICON = '<rect width="14" height="14" x="8" y="8" rx="2" ry="2" /><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" />';

const TRASH_ICON = '<path d="M10 11v6" /><path d="M14 11v6" /><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" /><path d="M3 6h18" /><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />';

/**
 * Drop an audio file anywhere on the window to get its text (beta).
 *
 * One overlay carries the whole thing: while a file is dragged over it says
 * what letting go will do, then it shows the work and the result -- text to
 * select, and Copy -- until it is closed. There is no page for it: the drop
 * is the way in, and it can happen from any page.
 *
 * On the Meetings page a drop makes a meeting instead -- transcript,
 * speakers and summary -- whether or not the setting is on, since that page
 * asks for nothing else.
 *
 * Every drop is claimed whether or not the feature is on. A file dropped
 * where nothing handles it is opened by the webview in place of the app:
 * an audio file became a full-window player with no way back.
 */
function bindDropTranscribe(): void {
  let dragDepth = 0;
  const carriesFiles = (event: DragEvent): boolean =>
    Array.from(event.dataTransfer?.types ?? []).includes("Files");
  const leaveDrag = (): void => {
    dragDepth = 0;
    if (element.dropOverlay.dataset.stage === "drag") closeDropOverlay();
  };

  document.addEventListener("dragenter", (event) => {
    if (!carriesFiles(event)) return;
    event.preventDefault();
    dragDepth += 1;
    if (dragDepth > 1) return;
    if (meetingsShown()) {
      showDropHint(event, "Drop to make meeting notes");
      return;
    }
    if (!settings.transcribeOnDrop || transcribeBusy) return;
    showDropHint(event, "Drop to transcribe");
  });
  document.addEventListener("dragleave", (event) => {
    if (!carriesFiles(event)) return;
    dragDepth = Math.max(0, dragDepth - 1);
    if (dragDepth === 0) leaveDrag();
  });
  document.addEventListener("dragover", (event) => event.preventDefault());
  document.addEventListener("drop", (event) => {
    event.preventDefault();
    dragDepth = 0;
    const file = event.dataTransfer?.files?.[0];
    if (meetingsShown()) {
      closeDropOverlay();
      if (file && isAudioFile(file)) void importAudioFile(file);
      return;
    }
    if (!settings.transcribeOnDrop || transcribeBusy) return;
    if (!file || !isAudioFile(file)) {
      closeDropOverlay();
      return;
    }
    void transcribeDroppedFile(file);
  });
  // A drag that leaves through the window edge fast can skip its last
  // dragleave; losing focus is the other sign it has gone.
  window.addEventListener("blur", leaveDrag);

  element.dropOverlayClose.addEventListener("click", closeDropOverlay);
  // The backdrop closes a finished result, not work still under way.
  element.dropOverlay.addEventListener("click", (event) => {
    const stage = element.dropOverlay.dataset.stage;
    if (event.target === element.dropOverlay && (stage === "done" || stage === "error")) {
      closeDropOverlay();
    }
  });
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || element.dropOverlay.hidden) return;
    if (element.dropOverlay.dataset.stage === "working") return;
    event.stopPropagation();
    closeDropOverlay();
  }, true);
  element.dropOverlayCopy.addEventListener("click", () => {
    const text = element.dropOverlayText.textContent ?? "";
    if (!text) return;
    void navigator.clipboard.writeText(text);
    element.dropOverlayCopy.textContent = "Copied";
    setTimeout(() => {
      element.dropOverlayCopy.textContent = "Copy";
    }, 900);
  });
}

type DropStage = "drag" | "working" | "done" | "error";

function setDropStage(stage: DropStage, title: string, hint: string): void {
  element.dropOverlay.dataset.stage = stage;
  element.dropOverlayTitle.textContent = title;
  element.dropOverlayHint.textContent = hint;
  element.dropOverlayText.hidden = stage !== "done";
  element.dropOverlayCopy.hidden = stage !== "done";
  element.dropOverlayClose.hidden = stage === "drag" || stage === "working";
  element.dropOverlay.hidden = false;
}

/**
 * Says what letting go will do. The file cannot be read before the drop,
 * but its type usually can, so a PDF is told it will be ignored.
 */
function showDropHint(event: DragEvent, title: string): void {
  const known = Array.from(event.dataTransfer?.items ?? [])
    .filter((item) => item.kind === "file" && item.type !== "")
    .map((item) => item.type);
  const notAudio = known.length > 0 && !known.some((type) => type.startsWith("audio/"));
  element.dropOverlay.dataset.refuse = String(notAudio);
  setDropStage(
    "drag",
    notAudio ? "Only audio files can be transcribed" : title,
    notAudio
      ? "WAV, MP3, M4A, and other formats WebKit can decode."
      : `The audio stays on ${THIS_DEVICE}.`,
  );
}

function closeDropOverlay(): void {
  if (element.dropOverlay.dataset.stage === "working") return;
  element.dropOverlay.hidden = true;
  element.dropOverlay.dataset.stage = "drag";
  element.dropOverlay.dataset.refuse = "false";
  element.dropOverlayText.textContent = "";
}

/** Decodes, transcribes and saves a dropped file, in the overlay. */
async function transcribeDroppedFile(file: File): Promise<void> {
  transcribeBusy = true;
  element.dropOverlay.dataset.refuse = "false";
  setDropStage("working", "Transcribing…", file.name);
  try {
    const wav = await audioFileToMonoWav(file);
    const { text } = await host().transcribe(wav);
    const trimmed = (text ?? "").trim();
    if (!trimmed) {
      setDropStage("error", "No words found", `${file.name} has no speech Waveform could hear.`);
      return;
    }
    entries = await host().saveDictation(trimmed, wav);
    freshId = entries[0]?.id ?? null;
    renderHistory();
    element.dropOverlayText.textContent = trimmed;
    setDropStage("done", file.name, "Saved to Dictations");
  } catch (error) {
    setDropStage(
      "error",
      "Could not transcribe",
      error instanceof Error ? error.message : String(error),
    );
  } finally {
    transcribeBusy = false;
  }
}

function toggleSearch(open: boolean): void {
  searchOpen = open;
  element.search.classList.toggle("is-open", open);
  element.searchButton.setAttribute("aria-expanded", String(open));

  if (open) {
    element.searchField.focus();
    return;
  }
  element.searchField.value = "";
  if (query !== "") {
    query = "";
    renderHistory();
  }
}

/** The day carries the date, so each row only needs its clock time. */
function formatTime(timestamp: number): string {
  return new Date(timestamp)
    .toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })
    .toLowerCase();
}

function formatDay(timestamp: number): string {
  const when = new Date(timestamp);
  const midnight = new Date();
  midnight.setHours(0, 0, 0, 0);
  const days = Math.floor((midnight.getTime() - when.getTime()) / 86_400_000) + 1;

  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return when.toLocaleDateString([], { weekday: "long" });
  if (when.getFullYear() === new Date().getFullYear()) {
    return when.toLocaleDateString([], { day: "numeric", month: "long" });
  }
  return when.toLocaleDateString([], { day: "numeric", month: "long", year: "numeric" });
}


function toggleSettings(open: boolean, page = "general"): void {
  if (open && promptEditorKind) togglePromptEditor(false);
  // Settings covers the list, and with it the button that would pause.
  if (open) stopPlayback();
  settingsOpen = open;
  element.settingsPanel.hidden = !open;
  element.scrim.hidden = !open && !promptEditorKind;
  if (!open) return;
  showSettingsPage(page);
  void host().getHotkeyStatus().then((status) => {
    hotkeyStatus = status;
    renderHotkeyStatus();
  });
  void host().getAiStatus().then(renderAiStatus);
}

/**
 * Opens or closes the instruction editor over the settings panel.
 *
 * The cards only show a preview; editing happens here so two long prompts do
 * not take the whole page. Reset puts the selected level's default back into
 * the field; Save is what writes it. Closing without Save leaves the stored
 * prompt alone.
 *
 * The panel is closed underneath rather than stacked with, because two dialogs
 * deep is one too many to find the way out of -- and put back on the way out,
 * since the cards that open this are on one of its pages.
 */
function togglePromptEditor(open: boolean, kind: "transform" | "polish" = "transform"): void {
  if (!open) {
    promptEditorKind = null;
    element.promptEditor.hidden = true;
    if (promptEditorFromSettings) {
      promptEditorFromSettings = false;
      toggleSettings(true, settingsPage);
      return;
    }
    element.scrim.hidden = !settingsOpen;
    return;
  }
  promptEditorFromSettings = settingsOpen;
  if (settingsOpen) toggleSettings(false);
  promptEditorKind = kind;
  element.promptEditorTitle.textContent = kind === "transform" ? "Dictation" : "Selection";
  element.promptEditorWhere.textContent =
    kind === "transform"
      ? transformPromptWhere(settings.polishLevel)
      : "Used when you polish selected text with the shortcut.";
  element.promptEditorBody.value =
    kind === "transform" ? settings.transformPrompt : settings.polishPrompt;
  element.promptEditor.hidden = false;
  element.scrim.hidden = false;
  element.promptEditorBody.focus();
}

/**
 * Which level the dictation instruction belongs to.
 *
 * At None nothing runs it, and the card says so rather than showing an
 * instruction that reads as though it were in force.
 */
function transformPromptWhere(level: PolishLevel): string {
  if (level === "none") return "Not used while Tidy is off";
  return "Used on every dictation";
}

/** First lines of each prompt on the cards, so the page stays scannable. */
function renderPromptPreviews(next: AppSettings = settings): void {
  element.transformPromptWhere.textContent = transformPromptWhere(next.polishLevel);
  element.transformPromptPreview.textContent = promptPreview(next.transformPrompt);
  element.polishPromptPreview.textContent = promptPreview(next.polishPrompt);
}

function promptPreview(text: string): string {
  const compact = text.replace(/\s+/g, " ").trim();
  if (compact.length <= 140) return compact;
  return `${compact.slice(0, 139).trimEnd()}…`;
}

/* ==========================================================================
 * The first-run wizard.
 *
 * Four pages: what the app is, the key you hold, the three macOS permissions,
 * and a short script to say out loud. Nothing about models is asked. The
 * speech model is the most accurate one this Mac can hold and the polish
 * model is the smallest local one; both start downloading on the welcome page
 * and arrive while the other questions are answered, with one quiet line at
 * the foot of the window saying how far along they are.
 *
 * The key comes before the permissions so the Input Monitoring prompt is
 * about a key already chosen. The permissions page has no way past it: the
 * app cannot hear you, see the key or type the result without them. It moves
 * on by itself once the last one is granted.
 *
 * The practice page is the payoff. Each line teaches one gesture, and the
 * app hears it -- a dictation made with Waveform in front goes to the history
 * rather than being pasted anywhere, which is exactly the event this page
 * waits on -- so nobody leaves the wizard without having dictated once.
 * ========================================================================== */

const WIZARD_STEPS = ["welcome", "shortcut", "permissions", "practice", "done"] as const;
type WizardStep = (typeof WIZARD_STEPS)[number];

/**
 * Opens the wizard, if this is the install it was written for.
 *
 * Two conditions, not one. The flag alone is not enough: it arrived after the
 * app did, so every settings file written before it reads as a fresh install,
 * and an existing user would be handed the wizard on the morning they
 * updated. A machine that has already dictated has plainly been through this,
 * so it is marked done without ever being shown.
 */
function maybeOpenWizard(): void {
  if (settings.onboardingCompleted) return;
  if (lifetimeSessions > 0) {
    void patchSettings({ onboardingCompleted: true });
    return;
  }
  openWizard();
}

function openWizard(): void {
  // Anything else modal would be underneath this, which is two dialogs deep
  // with the lower one unreachable.
  if (settingsOpen) toggleSettings(false);
  if (promptEditorKind) togglePromptEditor(false);

  practiceHeard = [];
  practiceState = "idle";
  keypickExpanded = false;
  void startDefaultSpeechModel();
  startPolishDefault();
  showWizardStep("welcome");
}

/**
 * Sets the speech language, and follows it with the default TinyASR pack.
 *
 * Only for someone still on the default pack for the language they had: going
 * from English to Hindi on the English pack moves to the Hindi pack, and back.
 * A model somebody picked themselves stays, whatever the language.
 */
async function changeSpeechLanguage(language: SpeechLanguageCode): Promise<void> {
  const onDefault = settings.modelId === defaultSpeechModelFor(settings.speechLanguage);
  const next = defaultSpeechModelFor(language);
  if (!onDefault || next === null || next === settings.modelId) {
    await patchSettings({ speechLanguage: language });
    return;
  }
  await patchSettings({ speechLanguage: language, modelId: next });
  await refreshModelInstalled();
  if (!modelInstalled) await downloadModel(next).catch(() => {});
}

/**
 * Selects the speech model and starts fetching it, before anything is asked.
 *
 * The TinyASR pack for the speech language, where there is one. Otherwise
 * Parakeet, unless this Mac cannot hold it, in which case `chooseModel` steps
 * down to the most accurate one that fits. Only from the factory default: a
 * model somebody picked in Settings before reopening this is their answer.
 *
 * The download is not awaited and its failure is not reported here. The line
 * at the foot of the wizard and the setup card behind it both say when the
 * model is missing, and the card offers to fetch it again.
 */
async function startDefaultSpeechModel(): Promise<void> {
  if (settings.modelId === DEFAULT_SETTINGS.modelId) {
    const pack = defaultSpeechModelFor(settings.speechLanguage);
    if (pack) {
      if (pack !== settings.modelId) await patchSettings({ modelId: pack });
    } else {
      const catalog = await host().getModelCatalog().catch(() => []);
      const fits = new Map(catalog.map((model) => [model.id, model.fit]));
      const choice = chooseModel(DEFAULT_LADDER_INDEX, (id) => fits.get(id) ?? null);
      if (choice.id !== settings.modelId) await patchSettings({ modelId: choice.id });
    }
  }
  await refreshModelInstalled();
  if (!modelInstalled) await downloadModel(settings.modelId).catch(() => {});
}

/**
 * Starts a first run on Light, rewriting here on this Mac.
 *
 * The stored defaults stay where they are, and this is set on the way into
 * the wizard instead, because the two cannot be moved for the same reasons.
 * `polishLevel` could be: a settings file older than the levels carries
 * `transformOnDictate`, so it never falls through to the default. But
 * `polishEngine` has no such fallback -- a file written before that field
 * existed takes whatever the default is, and moving it to "local" would
 * quietly switch everybody already polishing through OpenRouter onto a model
 * they have not downloaded. So the new answer is given to new installs only,
 * which is exactly who is looking at this wizard.
 *
 * Only from the factory settings. Somebody who changed either in Settings
 * and then reopened this has answered it, and reopening must not overrule
 * them.
 */
function startPolishDefault(): void {
  if (settings.polishLevel !== DEFAULT_SETTINGS.polishLevel) return;
  if (settings.polishEngine !== DEFAULT_SETTINGS.polishEngine) return;
  void patchSettings({
    polishLevel: "light",
    transformPrompt: transformPromptFor("light"),
    polishEngine: "local",
  }).then(prefetchPolishModel);
}

/**
 * Fetches the model that does the rewriting.
 *
 * Silent, like the speech model, and on a separate lane -- Rust runs one
 * speech download and one polish download, so this does not queue behind the
 * voice still arriving. Whichever local model is selected is the one fetched,
 * which on a fresh install is the smallest.
 */
async function prefetchPolishModel(): Promise<void> {
  if (settings.polishLevel === "none") return;
  if (polishDownloading !== null) return;
  const catalog = await host().getPolishModelCatalog().catch(() => []);
  // The fallback covers a stored id the catalogue no longer carries.
  const wanted =
    catalog.find((model) => model.id === settings.localModelId) ??
    catalog.find((model) => model.id === DEFAULT_POLISH_MODEL_ID);
  if (!wanted || wanted.installed) return;
  await downloadPolishModel(wanted.id).catch(() => {});
}

/** The polish model as the catalogue last described it. */
async function readPolishModel(): Promise<void> {
  const catalog = await host().getPolishModelCatalog().catch(() => []);
  wizardPolishModel =
    catalog.find((model) => model.id === settings.localModelId) ??
    catalog.find((model) => model.id === DEFAULT_POLISH_MODEL_ID) ??
    null;
}

function showWizardStep(step: WizardStep): void {
  // Entered with something still to grant is what lets the page move on by
  // itself later. Coming back to it with all three on must not bounce
  // straight forward again.
  if (step === "permissions") permissionsPending = !permissionSteps().every((one) => one.done);
  wizardStep = step;
  // The frame reads this: the welcome page centres and enlarges its button.
  element.wizard.dataset.step = step;
  element.wizard.hidden = false;
  // `aria-modal` tells a screen reader the rest is out of play and does
  // nothing about Tab, which would otherwise walk straight off the wizard
  // into a sidebar and a settings button that are covered but still live.
  element.app.inert = true;
  for (const section of Array.from(
    element.wizard.querySelectorAll<HTMLElement>(".wizard-step"),
  )) {
    section.hidden = section.dataset.step !== step;
  }
  renderWizard();
  const target =
    step === "shortcut"
      ? element.keypick.querySelector<HTMLElement>('[aria-checked="true"]')
      : step === "permissions"
        ? element.wizardChecklist.querySelector<HTMLElement>("button")
        : null;
  (target ?? (element.wizardNext.hidden ? null : element.wizardNext))?.focus();
}

/** Everything on the frame that depends on which step is up. */
function renderWizard(): void {
  if (wizardStep === null) return;
  const step = wizardStep;
  element.wizardNext.textContent = wizardNextLabel(step);
  element.wizardNext.disabled = !wizardCanAdvance(step);
  // The practice page is finished by talking, not by clicking.
  element.wizardNext.hidden = step === "practice";
  element.wizardBack.hidden = step === "welcome" || step === "done";
  element.wizardSkip.hidden = step !== "practice";

  renderWizardDots(step);
  renderWizardDownloads();
  if (step === "shortcut") renderKeypick();
  if (step === "permissions") {
    renderWizardChecklist();
    leavePermissionsWhenGranted();
  }
  watchPermissions(step === "permissions");
  if (step === "practice") renderPractice();
  if (step === "done") renderPracticeResult();
}

function wizardNextLabel(step: WizardStep): string {
  if (step === "welcome") return "Get started";
  if (step === "done") return "Start using Waveform";
  if (step === "shortcut") {
    const binding = getHotkeyBinding(settings.hotkeyId);
    return binding ? `Continue with ${binding.label}` : "Continue";
  }
  return "Continue";
}

/** One dash per page after the welcome, filled up to the one that is up. */
function renderWizardDots(step: WizardStep): void {
  const at = WIZARD_STEPS.indexOf(step);
  element.wizardDots.hidden = step === "welcome";
  for (const dot of Array.from(element.wizardDots.children) as HTMLElement[]) {
    const index = WIZARD_STEPS.findIndex((one) => one === dot.dataset.for);
    dot.dataset.state = index <= at ? "on" : "off";
  }
}

/**
 * The one line at the foot of the wizard about the two downloads.
 *
 * Speech first, because nothing can be dictated without it; then the polish
 * model, which only changes how the words come out. Once both are here the
 * line says so and stops moving.
 */
function renderWizardDownloads(): void {
  const line = element.wizardDownloads;
  line.hidden = wizardStep === "done";
  const polish = wizardPolishModel;
  const polishPending =
    settings.polishLevel !== "none" && polish !== null && !polish.installed;

  let percent: number | null = null;
  if (!modelInstalled) {
    element.wizardDownloadsText.textContent = "Getting Waveform ready";
    percent = downloading === settings.modelId ? speechPercent : 0;
  } else if (polishPending) {
    element.wizardDownloadsText.textContent = "Speech ready · tidy-up model";
    percent = polishDownloading !== null ? polishPercent : 0;
  } else {
    element.wizardDownloadsText.textContent = "Ready to dictate";
  }
  line.dataset.state = percent === null ? "ready" : "working";
  element.wizardDownloadsTrack.hidden = percent === null;
  element.wizardDownloadsBar.style.width = `${percent ?? 0}%`;
  if (percent !== null) element.wizardDownloadsText.textContent += ` · ${percent}%`;
}

/**
 * Whether the permissions are being reported at all.
 *
 * The three booleans start false and are filled in by the native helper, so
 * "not granted" and "nobody has told us yet" arrive looking identical. That
 * matters because the page they gate has no way past it: a helper that is
 * not running, or one that cannot read the microphone's status, would hold
 * somebody on the permissions page with a disabled button and no
 * explanation -- and every switch already flipped in System Settings.
 *
 * Which is not hypothetical. It happened here: a dev build launched outside
 * LaunchServices had its permissions attributed elsewhere, so the helper
 * reported false for grants that were real, and the wizard would not move.
 */
function permissionsAreKnown(): boolean {
  if (hotkeyStatus === null) return false;
  // `running` is the helper process; without it the two booleans are stale
  // defaults rather than answers.
  if (!hotkeyStatus.running) return false;
  return hotkeyStatus.microphone !== "unknown";
}

/** Whether this step has been answered well enough to leave. */
function wizardCanAdvance(step: WizardStep): boolean {
  if (step !== "permissions") return true;
  // Gate on denial, never on ignorance. Refusing to advance because nothing
  // answered is the difference between a firm wizard and a trapped one.
  if (!permissionsAreKnown()) return true;
  return permissionSteps().every((one) => one.done);
}

/**
 * The three macOS permissions, named rather than filtered by exception.
 *
 * A download is not a permission, and neither is anything else that might be
 * added to the setup list later; this list is also the page's gate.
 */
const WIZARD_PERMISSIONS = ["microphone", "accessibility", "input-monitoring"] as const;

function permissionSteps(): SetupStep[] {
  return setupSteps().filter((step) =>
    WIZARD_PERMISSIONS.some((id) => id === step.id),
  );
}

/* -------------------------------------------------------------------------
 * 1. The key
 * ---------------------------------------------------------------------- */

/**
 * Three keys up front, three behind "More keys".
 *
 * Fn is the default and the only one that does nothing else on its own; the
 * right-hand Option and Command are the two people reach for next. The rest
 * are offered, not advertised.
 */
// Windows has no Fn to offer, and its Command keys are Ctrl; see hotkeys.ts.
const KEYPICK_MAIN: readonly HotkeyBindingId[] = IS_WINDOWS
  ? ["right-option", "right-command"]
  : ["fn", "right-option", "right-command"];
const KEYPICK_MORE: readonly HotkeyBindingId[] = ["left-option", "left-command", "right-shift"];

/**
 * Pressing a modifier picks it. Fn is listed for keyboards that report it;
 * most do not reach a web view, which is what the buttons are for.
 */
const KEYPICK_CODES: Record<string, HotkeyBindingId> = {
  Fn: "fn",
  AltRight: "right-option",
  AltLeft: "left-option",
  ...(IS_WINDOWS
    ? { ControlRight: "right-command", ControlLeft: "left-command" }
    : { MetaRight: "right-command", MetaLeft: "left-command" }),
  ShiftRight: "right-shift",
};

function renderKeypick(): void {
  // A key from the second row that is already chosen keeps the row open,
  // or the choice would be invisible.
  const expanded = keypickExpanded || KEYPICK_MORE.includes(settings.hotkeyId);
  const ids = expanded ? [...KEYPICK_MAIN, ...KEYPICK_MORE] : KEYPICK_MAIN;
  element.keypick.replaceChildren(
    ...ids.map((id) => {
      const binding = getHotkeyBinding(id);
      const option = document.createElement("button");
      option.type = "button";
      option.className = "keypick-option";
      option.dataset.hotkey = id;
      option.setAttribute("role", "radio");
      option.setAttribute("aria-checked", String(id === settings.hotkeyId));

      const cap = document.createElement("kbd");
      cap.className = "keypick-cap";
      cap.textContent = binding?.glyph ?? id;
      const name = document.createElement("span");
      name.className = "keypick-name";
      name.textContent = binding?.label ?? id;
      if (id === DEFAULT_HOTKEY_ID) {
        const note = document.createElement("small");
        note.textContent = "Recommended";
        name.append(note);
      }
      option.append(cap, name);
      return option;
    }),
  );
  element.keypickMore.hidden = expanded;
  // Reserved, not removed: collapsing it would move the button under the
  // pointer that just picked a key.
  element.wizardFnNote.classList.toggle("is-reserved", settings.hotkeyId !== "fn");
}

function pickKey(id: HotkeyBindingId): void {
  if (KEYPICK_MORE.includes(id)) keypickExpanded = true;
  if (id === settings.hotkeyId) return;
  void patchSettings({ hotkeyId: id });
}

/* -------------------------------------------------------------------------
 * The keyboard on the Dictation page
 * ---------------------------------------------------------------------- */

/**
 * The two rows of a Mac keyboard that hold every key Waveform can watch.
 *
 * Drawn rather than listed. The whole difference between Left Option and
 * Right Option is which thumb reaches it, and a column of names made you read
 * all six labels to discover that -- while a keyboard says it without a word.
 *
 * `u` is the key's width in twelfths of a letter key -- a grid column count,
 * not a flex weight. Every row sums to 60, so the rows are exactly as wide as
 * each other: with flex and a gap, a row of twelve keys lost twice as much
 * width to gaps as a row of eight and came up visibly short. The keys with no
 * `id` are not offered: Control and the arrows are not held comfortably, the
 * space bar types, and the left Shift has no binding. They are drawn anyway
 * and dimmed, because the ones that can be chosen are only findable relative
 * to the ones that cannot.
 */
interface KeyboardKey {
  id?: HotkeyBindingId;
  glyph: string;
  u: number;
  /** A letter key: drawn as an unlabelled cap, purely to shape the row. */
  filler?: boolean;
}

const KEYBOARD_COLUMNS = 60;

const KEYBOARD_ROWS: readonly (readonly KeyboardKey[])[] = [
  [
    { glyph: "\u21E7", u: 10 },
    ...Array.from({ length: 10 }, () => ({ glyph: "", u: 4, filler: true })),
    { id: "right-shift", glyph: "\u21E7", u: 10 },
  ],
  [
    { id: "fn", glyph: "fn", u: 5 },
    { glyph: "\u2303", u: 5 },
    { id: "left-option", glyph: "\u2325", u: 5 },
    { id: "left-command", glyph: "\u2318", u: 7 },
    { glyph: "", u: 21, filler: true },
    { id: "right-command", glyph: "\u2318", u: 7 },
    { id: "right-option", glyph: "\u2325", u: 5 },
    { glyph: "\u25C0\u25B6", u: 5 },
  ],
];

/**
 * What choosing each key costs you, which the old list did not say at all.
 *
 * Six equally-weighted options with no guidance is not a choice, it is a
 * quiz. These are the reasons somebody would pick one over another.
 */
const KEY_ADVICE: Partial<Record<HotkeyBindingId, string>> = {
  fn: "The default, and the only one here that does nothing else on its own.",
  "left-option": "Option is free on most keyboards, and this one falls under your left thumb.",
  "right-option": "Option is free on most keyboards, and this one falls under your right thumb.",
  "left-command": "Command starts most keyboard shortcuts, so it is the busiest key on this row.",
  "right-command": "Command starts most keyboard shortcuts, so it is the busiest key on this row.",
  "right-shift": "Rarely held on its own, and easy to reach without moving your hand.",
};

/** The keyboard picker on the Dictation page. */
function renderKeyboard(target: HTMLElement, caption: HTMLElement): void {
  for (const row of KEYBOARD_ROWS) {
    const width = row.reduce((total, key) => total + key.u, 0);
    // Not a guard against user input -- a guard against editing the table
    // above and quietly pushing a key onto a second line.
    if (width !== KEYBOARD_COLUMNS) {
      void host().log("error", "wizard", `Keyboard row is ${width} of ${KEYBOARD_COLUMNS} columns`);
    }
  }

  target.replaceChildren(
    ...KEYBOARD_ROWS.map((row) => {
      const line = document.createElement("div");
      line.className = "keyboard-row";
      line.append(
        ...row.map((key) => {
          const binding = key.id ? getHotkeyBinding(key.id) : null;
          // A key that can be chosen is a button; one that cannot is not,
          // so it is not in the tab order and cannot be clicked at all.
          const cap = document.createElement(binding ? "button" : "span");
          cap.className = "keyboard-key";
          cap.style.gridColumn = `span ${key.u}`;
          cap.textContent = key.glyph;
          if (key.filler) cap.dataset.filler = "true";
          if (!binding) {
            cap.dataset.available = "false";
            return cap;
          }
          (cap as HTMLButtonElement).type = "button";
          cap.dataset.hotkey = binding.id;
          cap.setAttribute("role", "radio");
          cap.setAttribute("aria-checked", String(binding.id === settings.hotkeyId));
          cap.setAttribute("aria-label", binding.label);
          cap.title = binding.label;
          return cap;
        }),
      );
      return line;
    }),
  );

  // The glyphs on the keys are shared -- two Commands, two Options -- so the
  // caption is what says which one is chosen, in words.
  const chosen = getHotkeyBinding(settings.hotkeyId);
  caption.replaceChildren();
  if (chosen) {
    const name = document.createElement("strong");
    // The glyph as well as the name. The name is what disambiguates the two
    // Commands and the two Options, and the glyph is what is actually
    // printed on the key you are about to go and hold.
    name.textContent = `${chosen.label} (${hotkeyKeycap(chosen)})`;
    caption.append(name, text(` ${KEY_ADVICE[chosen.id] ?? ""}`));
  } else {
    caption.append(text("Pick a key to hold while you speak."));
  }
}

/* -------------------------------------------------------------------------
 * 2. The permissions
 * ---------------------------------------------------------------------- */

/**
 * The same three rows the Setup page draws, from the same list.
 *
 * Built here rather than moved out into a shared helper because the Setup
 * page's version carries the model step and this one must not: the download
 * is already running behind this page, and a row offering to start it again
 * would be a second Download button for a file that is arriving.
 */
function renderWizardChecklist(): void {
  const outstanding = permissionSteps().filter((step) => !step.done);
  // A Continue that is greyed out with no reason beside it is a dead end.
  element.wizardPermissionsNote.textContent =
    outstanding.length === 0
      ? IS_WINDOWS
        ? "If the microphone stays off, turn on Settings › Privacy & security › Microphone › Let desktop apps access your microphone."
        : "macOS ties these to the app's signature. If one looks granted but is refused, remove Waveform from the list and add it again."
      : permissionsAreKnown()
        ? "Switched one on and it still says off? Quit and reopen Waveform."
        : "These cannot be read just now, so this page will not hold you up. The card on Transcripts will keep offering them.";

  element.wizardChecklist.replaceChildren(
    ...permissionSteps().map((step) => {
      const row = document.createElement("li");
      row.className = "check";
      row.dataset.check = step.id;
      row.dataset.done = String(step.done);

      const mark = document.createElement("span");
      mark.className = "check-mark";
      mark.setAttribute("aria-hidden", "true");

      const body = document.createElement("span");
      body.className = "check-body";
      const title = document.createElement("strong");
      title.textContent = step.title;
      body.append(title);

      // A granted permission needs no instructions for granting it.
      if (!step.done) {
        const detail = document.createElement("small");
        detail.textContent = step.detail;
        body.append(detail);
      }

      row.append(mark, body);

      if (!step.done) {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "pill-button is-primary";
        button.dataset.fix = step.id;
        button.textContent = step.action;
        row.append(button);
      }
      return row;
    }),
  );
}

/**
 * Moves on a beat after the last switch is flipped.
 *
 * The beat is so the third tick is seen landing; without it the page
 * vanishes the instant System Settings is closed, which reads as a skip.
 */
function leavePermissionsWhenGranted(): void {
  if (!permissionsPending) return;
  if (!permissionsAreKnown()) return;
  if (!permissionSteps().every((one) => one.done)) return;
  permissionsPending = false;
  window.setTimeout(() => {
    if (wizardStep === "permissions") void advanceWizard();
  }, 700);
}

/**
 * Re-reads the permissions while that page is the one on screen.
 *
 * All three are granted in System Settings, in another window, and two of
 * them never tell this one anything: the native helper notices within a
 * second and a half, but nothing asks it while the click that opened System
 * Settings is the last thing that happened. So the row kept its Allow button
 * long after the switch had been flipped, which reads as a button that does
 * not work.
 *
 * Only while the page is up, and stopped on the way out: this is a poll, and
 * one that outlived the step it belongs to would run for the life of the app.
 */
function watchPermissions(on: boolean): void {
  if (permissionWatch !== null) {
    clearInterval(permissionWatch);
    permissionWatch = null;
  }
  if (!on) return;
  permissionWatch = setInterval(() => {
    void host()
      .getHotkeyStatus()
      .then((status) => {
        // Rendering on every tick would rebuild the rows under the pointer
        // four times a second for no reason.
        if (JSON.stringify(status) === JSON.stringify(hotkeyStatus)) return;
        hotkeyStatus = status;
        renderHotkeyStatus();
      })
      .catch(() => {});
  }, 1_000);
}

/* -------------------------------------------------------------------------
 * 3. The practice script
 * ---------------------------------------------------------------------- */

interface PracticeLine {
  title: string;
  /** How to say it; `{key}` is the chosen key's glyph. */
  how: string;
  say: string;
  /** What the status row asks for before anything is heard. */
  start: string;
}

/**
 * Three lines, each teaching one thing: the basic gesture, that the ums are
 * taken out for you, and that a double tap keeps listening without holding.
 */
const PRACTICE_LINES: readonly PracticeLine[] = [
  {
    title: "Hold and speak",
    how: "Hold {key}, say the line, then let go.",
    say: "Hello Waveform, this is my first dictation.",
    start: "Hold {key} to start",
  },
  {
    title: "Ramble a little",
    how: "Keep the ums in. Waveform tidies them away for you.",
    say: "So, um, I think we should, uh, move the meeting to Friday afternoon.",
    start: "Hold {key} to start",
  },
  {
    title: "Go hands-free",
    how: "Tap {key} twice, talk as long as you like, then tap {key} again.",
    say: "Hands-free is handy for longer thoughts, when holding a key gets tiring.",
    start: "Tap {key} twice to start",
  },
];

function withKey(template: string): string {
  const binding = getHotkeyBinding(settings.hotkeyId);
  return template.replaceAll("{key}", binding?.glyph ?? "your key");
}

/** What a dictation came out as: the tidied version when there is one. */
function heardText(entry: SavedDictation): string {
  return entry.polishedText || entry.text;
}

/** A dictation landed while the practice page was up. */
function hearPractice(entry: SavedDictation): void {
  if (practiceHeard.length >= PRACTICE_LINES.length) return;
  // Silence or a misfire comes back empty; it is not a line said.
  if (!heardText(entry).trim()) return;
  practiceHeard = [...practiceHeard, entry];
  practiceState = "idle";
  renderPractice();
  if (practiceHeard.length < PRACTICE_LINES.length) return;
  window.setTimeout(() => {
    if (wizardStep === "practice") showWizardStep("done");
  }, 900);
}

/** The pill's state, mirrored onto the line being practised. */
function notePracticeState(state: DictationState): void {
  if (wizardStep !== "practice") return;
  practiceState = state;
  renderPractice();
}

function renderPractice(): void {
  const current = practiceHeard.length;
  element.practice.replaceChildren(
    ...PRACTICE_LINES.map((line, index) => {
      const state = index < current ? "done" : index === current ? "current" : "next";
      const row = document.createElement("li");
      row.className = "practice-line";
      row.dataset.state = state;

      const mark = document.createElement("span");
      mark.className = "practice-mark";
      mark.setAttribute("aria-hidden", "true");
      if (state !== "done") mark.textContent = String(index + 1);

      const body = document.createElement("span");
      body.className = "practice-body";
      const title = document.createElement("strong");
      title.textContent = line.title;
      const detail = document.createElement("small");
      const heard = practiceHeard[index];
      detail.textContent = heard ? `“${heardText(heard)}”` : withKey(line.how);
      body.append(title, detail);

      const head = document.createElement("span");
      head.className = "practice-head";
      head.append(mark, body);
      row.append(head);
      if (state !== "current") return row;

      const say = document.createElement("p");
      say.className = "practice-say";
      say.textContent = `“${line.say}”`;
      row.append(say, practiceStatus(line));
      return row;
    }),
  );
}

/** The row under the line being practised: the key, and what is happening. */
function practiceStatus(line: PracticeLine): HTMLElement {
  const status = document.createElement("span");
  status.className = "practice-status";
  status.dataset.state = practiceState;
  const cap = document.createElement("kbd");
  const binding = getHotkeyBinding(settings.hotkeyId);
  cap.textContent = binding?.glyph ?? "—";
  const words = document.createElement("span");
  words.textContent = !modelInstalled
    ? `Waiting for the speech model · ${downloading === settings.modelId ? speechPercent : 0}%`
    : practiceState === "listening"
      ? "Listening…"
      : practiceState === "transcribing"
        ? "Writing it down…"
        : withKey(line.start);
  const level = document.createElement("span");
  level.className = "practice-level";
  level.setAttribute("aria-hidden", "true");
  for (let bar = 0; bar < 5; bar += 1) level.append(document.createElement("span"));
  status.append(cap, words, level);
  return status;
}

/**
 * The ramble, as it came out, on the last page.
 *
 * The second line is the one worth showing back: it is the one where what
 * was said and what was typed differ, which is the tidy-up made visible.
 */
function renderPracticeResult(): void {
  const entry = practiceHeard[1] ?? practiceHeard[0];
  element.practiceResult.hidden = !entry;
  if (!entry) return;
  element.practiceResultText.textContent = heardText(entry);
  const said = entry.transcribedText?.trim() ?? "";
  const tidied = Boolean(entry.polishedText) && said !== "" && said !== entry.polishedText;
  element.practiceResultCaption.hidden = !tidied;
  element.practiceResultCaption.replaceChildren();
  if (!tidied) return;
  const badge = document.createElement("span");
  badge.className = "practice-badge";
  badge.textContent = "Tidied up";
  element.practiceResultCaption.append(badge, text(` You said “${said}”`));
}

/* -------------------------------------------------------------------------
 * Moving through it
 * ---------------------------------------------------------------------- */

async function advanceWizard(): Promise<void> {
  if (wizardStep === null) return;
  // Checked here as well as on the button: a disabled button is a rendering
  // of this rule, not the rule itself.
  if (!wizardCanAdvance(wizardStep)) return;
  const next = WIZARD_STEPS[WIZARD_STEPS.indexOf(wizardStep) + 1];
  if (!next) {
    closeWizard();
    return;
  }
  showWizardStep(next);
}

function retreatWizard(): void {
  if (wizardStep === null) return;
  const previous = WIZARD_STEPS[WIZARD_STEPS.indexOf(wizardStep) - 1];
  if (previous) showWizardStep(previous);
}

/**
 * Puts the wizard away for good, from the last page.
 *
 * The flag is the only thing written here; everything the wizard asks was
 * saved as it was answered, so quitting halfway through loses nothing.
 */
function closeWizard(): void {
  wizardStep = null;
  watchPermissions(false);
  element.wizard.hidden = true;
  element.app.inert = false;
  void patchSettings({ onboardingCompleted: true });
}

function wireWizard(): void {
  element.wizardNext.addEventListener("click", () => void advanceWizard());
  element.wizardBack.addEventListener("click", retreatWizard);
  element.wizardSkip.addEventListener("click", () => showWizardStep("done"));

  element.keypick.addEventListener("click", (event) => {
    const option = (event.target as HTMLElement).closest<HTMLElement>("[data-hotkey]");
    const id = option?.dataset.hotkey;
    if (isHotkeyBindingId(id)) pickKey(id);
  });
  element.keypickMore.addEventListener("click", () => {
    keypickExpanded = true;
    renderKeypick();
  });
  // On the window, because a modifier pressed with nothing focused goes to
  // the body and would never reach the picker.
  window.addEventListener("keydown", (event) => {
    if (wizardStep !== "shortcut") return;
    const id = KEYPICK_CODES[event.code] ?? KEYPICK_CODES[event.key];
    if (id) pickKey(id);
  });

  // The permission rows are rebuilt whenever one is granted, so the button is
  // found on the way up rather than bound to a node that will be replaced.
  element.wizardChecklist.addEventListener("click", (event) => {
    const button = (event.target as HTMLElement).closest<HTMLElement>("[data-fix]");
    if (button) resolveSetupStep(button.dataset.fix ?? "");
  });
}

// --- Toast and recording strip -------------------------------------------------

let toastTimer: number | null = null;

/**
 * One brief message at the bottom of the window, whatever page is up.
 *
 * Errors used to land in a corner of the Overview page, which is only seen
 * if the user happens to be there. This is seen from anywhere.
 */
function showToast(
  message: string,
  options: { tone?: "error"; action?: { label: string; run(): void }; durationMs?: number } = {},
): void {
  const toast = requireElement<HTMLElement>("toast");
  const text = requireElement<HTMLElement>("toast-text");
  const action = requireElement<HTMLButtonElement>("toast-action");
  const bar = requireElement<HTMLElement>("toast-bar");
  const duration = options.durationMs ?? (options.tone === "error" ? 8_000 : options.action ? 7_000 : 4_000);
  text.textContent = message;
  toast.classList.toggle("is-error", options.tone === "error");
  action.hidden = !options.action;
  if (options.action) {
    action.textContent = options.action.label;
    action.onclick = () => {
      options.action?.run();
      toast.hidden = true;
    };
  }
  toast.hidden = false;
  // The bar drains over the toast's life, so the time left is visible; it
  // is re-inserted so the animation starts again for each message.
  const fresh = bar.cloneNode(true) as HTMLElement;
  fresh.style.setProperty("--toast-ms", `${duration}ms`);
  bar.replaceWith(fresh);
  if (toastTimer !== null) window.clearTimeout(toastTimer);
  const dismiss = () => {
    toast.hidden = true;
  };
  toastTimer = window.setTimeout(dismiss, duration);
  // Hovering holds it: a toast with Undo should not vanish under the pointer.
  toast.onmouseenter = () => {
    if (toastTimer !== null) window.clearTimeout(toastTimer);
    toastTimer = null;
    fresh.style.animationPlayState = "paused";
  };
  toast.onmouseleave = () => {
    fresh.style.animationPlayState = "running";
    toastTimer = window.setTimeout(dismiss, 2_500);
  };
}

let recordingStrip: { title: string; since: number } | null = null;
let stripTicker: number | null = null;

/**
 * While a meeting records, every page but Meetings shows a strip with the
 * clock and Stop, and the sidebar item carries a dot. A live microphone is
 * never a surprise.
 */
function bindRecordingStrip(): void {
  requireElement<HTMLButtonElement>("recording-strip-stop").addEventListener("click", () => {
    void stopRecording();
  });
  requireElement<HTMLButtonElement>("recording-strip-open").addEventListener("click", () => {
    openView("meetings");
    openRecordingMeeting();
  });
  host().onMeetingState((event) => {
    recordingStrip = event.recording
      ? { title: event.title ?? "Meeting", since: event.startedAt ?? Date.now() }
      : null;
    renderRecordingStrip();
  });
  void host()
    .meetingRecorderStatus()
    .then((status) => {
      if (status.recording) {
        recordingStrip = { title: "Meeting", since: Date.now() };
        renderRecordingStrip();
      }
    })
    .catch(() => {});
}

function renderRecordingStrip(): void {
  const strip = requireElement<HTMLElement>("recording-strip");
  const dot = requireElement<HTMLElement>("meetings-dot");
  const onMeetings = !requireElement<HTMLElement>("view-meetings").hidden;
  dot.hidden = recordingStrip === null;
  strip.hidden = recordingStrip === null || onMeetings;
  if (recordingStrip === null) {
    if (stripTicker !== null) window.clearInterval(stripTicker);
    stripTicker = null;
    return;
  }
  requireElement<HTMLElement>("recording-strip-text").textContent =
    `Recording “${recordingStrip.title}” · ${clock(Date.now() - recordingStrip.since)}`;
  if (stripTicker === null) stripTicker = window.setInterval(renderRecordingStrip, 500);
}

function requireElement<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error(`Missing #${id}`);
  return node as T;
}

// --- Overview: calendar, insights, milestones, months -----------------------

/** Pulls the activity counts and redraws the Overview's lower half. */
async function refreshActivity(): Promise<void> {
  try {
    renderActivity(await host().getActivity());
  } catch {
    // The counters still show; the calendar stays empty rather than shimmering on.
    element.activityCalendar.classList.remove("is-loading");
  }
}

function renderActivity(activity: Activity): void {
  renderActivityCalendar(activity);
  renderInsights();
  renderMonths(activity);
  renderPace(activity);
}

/**
 * This week's words per minute as a half dial in the accent, filled to the
 * share of 200 the pace reaches. Greyed, with a nudge, until the week holds
 * enough speech.
 */
function renderPace(activity: Activity): void {
  const gauge = paceGauge(activity.pace);
  element.paceGauge.classList.toggle("is-waiting", !gauge.ready);
  element.paceGauge.style.setProperty("--pace", (gauge.fraction * 100).toFixed(2));
  element.paceNumber.textContent = gauge.ready ? String(gauge.wpm) : "—";
  element.paceComparison.textContent = gauge.ready ? gauge.comparison : "Dictate a little more this week to see your pace";
  element.paceGauge.setAttribute(
    "aria-label",
    gauge.ready ? `${gauge.wpm} words per minute this week` : "Speaking pace: not enough speech this week yet",
  );
}

/** The lifetime word count the hero already shows, read back as a number. */
function lifetimeWords(): number {
  return Number(element.statWords.textContent?.replace(/[^\d]/g, "") ?? 0) || 0;
}

/**
 * Half a year of days as a grid, Monday at the top: weekday labels down
 * the left, month names over the columns they start in, today ringed. The
 * cells are sized by the panel, not by a scroll bar, so today is always in
 * view. Days before the first word are drawn but kept quiet.
 */
function renderActivityCalendar(activity: Activity): void {
  const streak = streakCard(activity);
  element.streakCurrent.textContent = streak.current;
  element.streakLongest.textContent = streak.longest;
  element.streakCardBox.classList.toggle("is-live", activity.currentStreak > 0);
  element.activityActiveDays.textContent =
    activity.activeDays === 0
      ? "Nothing yet"
      : activity.activeDays === 1
        ? "1 day with words"
        : `${activity.activeDays.toLocaleString()} days with words`;

  const columns = calendar(activity.today, activity.days, FIVE_MONTH_WEEKS);
  const months = document.createElement("div");
  months.className = "activity-months";
  months.setAttribute("aria-hidden", "true");
  const weekdays = document.createElement("div");
  weekdays.className = "activity-weekdays";
  weekdays.setAttribute("aria-hidden", "true");
  for (const name of ["Mon", "", "Wed", "", "Fri", "", "Sun"]) {
    const label = document.createElement("span");
    label.textContent = name;
    weekdays.append(label);
  }
  const grid = document.createElement("div");
  grid.className = "activity-grid";
  columns.forEach((column, index) => {
    if (column.monthLabel) {
      const label = document.createElement("span");
      label.textContent = column.monthLabel;
      label.style.gridColumn = String(index + 1);
      months.append(label);
    }
    for (const cell of column.cells) {
      const box = document.createElement("i");
      box.className = "activity-cell";
      box.dataset.level = String(cell.level);
      if (cell.future) box.classList.add("is-future");
      if (cell.before) box.classList.add("is-before");
      if (cell.day === activity.today) box.classList.add("is-today");
      if (!cell.future) {
        box.dataset.day = cell.day;
        box.dataset.words = String(cell.words);
        box.dataset.phrases = String(cell.phrases);
      }
      grid.append(box);
    }
  });
  const corner = document.createElement("span");
  corner.className = "activity-corner";
  element.activityCalendar.replaceChildren(corner, months, weekdays, grid);
  element.activityCalendar.classList.remove("is-loading");
}

/** One tooltip for every cell, placed over the one under the pointer. */
function bindActivityTooltip(): void {
  const calendarBox = element.activityCalendar;
  const tip = element.activityTip;
  // One tooltip for the whole grid. Moving from cell to cell only changes its
  // text and glides it across; it is hidden only once the pointer has left the
  // calendar, after a short grace so brushing past the edge does not flash it.
  // The gaps between cells keep the last one rather than hiding.
  const OPEN_DELAY_MS = 60;
  const CLOSE_GRACE_MS = 120;
  let current: HTMLElement | null = null;
  let visible = false;
  let openTimer: number | undefined;
  let closeTimer: number | undefined;

  const fill = (cell: HTMLElement) => {
    const words = Number(cell.dataset.words ?? 0);
    const phrases = Number(cell.dataset.phrases ?? 0);
    const when = new Date(cell.dataset.day + "T12:00:00").toLocaleDateString(undefined, {
      weekday: "long",
      day: "numeric",
      month: "long",
    });
    const date = document.createElement("span");
    date.className = "activity-tip-date";
    date.textContent = when;
    const count = document.createElement("strong");
    count.textContent =
      words === 0
        ? "Nothing dictated"
        : `${words.toLocaleString()} ${words === 1 ? "word" : "words"} · ${phrases.toLocaleString()} ${phrases === 1 ? "phrase" : "phrases"}`;
    tip.replaceChildren(count, date);
  };

  // Above the cell, centred, and kept inside the panel.
  const place = (cell: HTMLElement) => {
    const panel = calendarBox.parentElement ?? calendarBox;
    const box = cell.getBoundingClientRect();
    const home = panel.getBoundingClientRect();
    const width = tip.offsetWidth;
    const centre = box.left + box.width / 2 - home.left;
    const left = Math.min(Math.max(8, centre - width / 2), home.width - width - 8);
    const top = box.top - home.top - tip.offsetHeight - 8;
    tip.style.transform = `translate3d(${Math.round(left)}px, ${Math.round(top)}px, 0)`;
    tip.style.setProperty("--tip-arrow", `${centre - left}px`);
  };

  const show = (cell: HTMLElement) => {
    window.clearTimeout(closeTimer);
    if (cell === current && (visible || openTimer !== undefined)) return;
    current = cell;
    if (visible) {
      fill(cell);
      place(cell);
      return;
    }
    if (openTimer !== undefined) return;
    openTimer = window.setTimeout(() => {
      openTimer = undefined;
      if (!current) return;
      // Placed where it opens with no glide, then faded in.
      tip.classList.add("is-snapping");
      tip.hidden = false;
      fill(current);
      place(current);
      void tip.offsetWidth;
      tip.classList.remove("is-snapping");
      tip.classList.add("is-visible");
      visible = true;
    }, OPEN_DELAY_MS);
  };

  const hide = () => {
    window.clearTimeout(openTimer);
    openTimer = undefined;
    window.clearTimeout(closeTimer);
    closeTimer = window.setTimeout(() => {
      tip.classList.remove("is-visible");
      visible = false;
      current = null;
    }, CLOSE_GRACE_MS);
  };

  calendarBox.addEventListener("pointermove", (event) => {
    const cell = (event.target as HTMLElement).closest<HTMLElement>(".activity-cell");
    if (cell?.dataset.day) show(cell);
    else window.clearTimeout(closeTimer);
  });
  calendarBox.addEventListener("pointerleave", hide);
}

/** The first thing on the page before any numbers arrive: the shape of a calendar. */
function renderActivityPlaceholder(): void {
  const today = dayKey(new Date());
  renderActivityCalendar({
    today,
    days: [],
    months: [],
    currentStreak: 0,
    longestStreak: 0,
    activeDays: 0,
    pace: NO_PACE,
  });
  element.activityCalendar.classList.add("is-loading");
  element.activityActiveDays.textContent = "";
  element.streakCurrent.textContent = "—";
  element.streakLongest.textContent = "";
}

/** Uses the lifetime word count the hero already shows. */
function renderInsights(): void {
  const words = lifetimeWords();
  const lines = insights(words);
  const headline = lines.find((line) => line.headline) ?? lines[0];
  element.insightHeadline.textContent = headline ? headline.text : "—";
  element.insightLede.textContent =
    words === 0 ? "Dictate something and this starts counting." : `${words.toLocaleString()} words so far. That is about`;
  renderMilestones(words);
}

/**
 * The next milestone, written out, and the ones already passed. Passing one
 * while the page is open warms the card once.
 */
function renderMilestones(words: number): void {
  const progress = milestoneProgress(words);
  // Only how many are behind, never the whole ladder ahead.
  const passed = progress.reached.length;
  const remaining = passed === 0 ? "" : `${passed} passed`;
  element.milestoneRemaining.textContent = remaining;
  if (progress.next === null) {
    element.milestoneNextLabel.textContent = "Every milestone reached";
    element.milestonePassed.textContent = `${words.toLocaleString()} words and counting.`;
  } else {
    element.milestoneNextLabel.textContent = `${progress.remaining.toLocaleString()} words to go`;
    element.milestonePassed.replaceChildren(
      progress.reached.length === 0 ? "To your first milestone, " : "To ",
      Object.assign(document.createElement("strong"), { textContent: `${progress.next.toLocaleString()} words` }),
      ` · ${Math.floor(progress.fraction * 100)}% of the way there`,
    );
  }
  element.milestoneFill.style.setProperty("--fill", `${(progress.fraction * 100).toFixed(2)}%`);
  element.milestoneFrom.textContent = progress.next === null ? "" : `${shortWords(progress.previous)} words`;
  element.milestoneTo.textContent = progress.next === null ? "" : `${shortWords(progress.next)} words`;

  const latest = progress.reached[progress.reached.length - 1] ?? null;
  const celebrate = milestonesSeen !== null && latest !== null && latest > milestonesSeen;
  milestonesSeen = latest ?? 0;
  if (celebrate && latest !== null) {
    element.milestonePanel.classList.add("is-celebrating");
    element.milestoneRemaining.textContent = `${latest.toLocaleString()} words — a new milestone`;
    window.clearTimeout(celebrationTimer);
    celebrationTimer = window.setTimeout(() => {
      element.milestonePanel.classList.remove("is-celebrating");
      element.milestoneRemaining.textContent = remaining;
    }, 4_000);
  }
}

/** The largest milestone passed at the last render; null before the first. */
let milestonesSeen: number | null = null;
let celebrationTimer: number | undefined;

/** The tallest month's bar, in pixels. */
const MONTH_BAR_PX = 48;

/** 1,000 → "1k", 2,500,000 → "2.5M". */
function shortCount(value: number): string {
  if (value >= 1_000_000) {
    const m = value / 1_000_000;
    return `${Number.isInteger(m) ? m : m.toFixed(1)}M`;
  }
  if (value >= 1_000) return `${value / 1_000}k`;
  return String(value);
}

/**
 * The months since the first one with words, as bars on a baseline, this
 * month in the accent with its change on last month as a pill. One or two
 * months stand comfortably in the middle rather than stretching to fill.
 */
function renderMonths(activity: Activity): void {
  const bars = monthBars(activity.today, activity.months);
  const current = bars[bars.length - 1];
  const delta = monthDelta(bars);
  const change = monthChange(bars);
  element.monthsChange.hidden = change === "";
  element.monthsChange.textContent = change;
  element.monthsChange.className = `change-pill ${delta === null ? "is-flat" : delta > 0 ? "is-up" : delta < 0 ? "is-down" : "is-flat"}`;
  element.monthsThis.textContent = current
    ? current.words === 0
      ? "Nothing this month yet"
      : `This month: ${current.words.toLocaleString()} words on ${current.activeDays} ${current.activeDays === 1 ? "day" : "days"}`
    : "";
  const max = Math.max(1, ...bars.map((bar) => bar.words));
  element.monthBars.classList.toggle("is-few", bars.length <= 4);
  element.monthBars.replaceChildren(
    ...bars.map((bar) => {
      const column = document.createElement("div");
      column.className = "month-bar";
      if (bar.current) column.classList.add("is-current");
      if (bar.words === 0) column.classList.add("is-quiet");
      column.title = `${bar.label}: ${bar.words.toLocaleString()} words, ${bar.phrases.toLocaleString()} phrases`;
      const value = document.createElement("b");
      value.textContent = bar.words === 0 ? "" : shortCount(bar.words >= 1_000 ? Math.round(bar.words / 100) * 100 : bar.words);
      const fill = document.createElement("i");
      // The tallest bar leaves room above it for its count and below for the label.
      fill.style.height = `${bar.words === 0 ? 3 : Math.max(4, Math.round((bar.words / max) * MONTH_BAR_PX))}px`;
      const label = document.createElement("small");
      label.textContent = bar.label.split(" ")[0] ?? bar.label;
      column.append(value, fill, label);
      return column;
    }),
  );
}
