/**
 * Modifier keys that can act as a push-to-talk trigger.
 *
 * These are deliberately modifier-only: a dictation key is held down while you
 * speak, so it must not type anything on its own. macOS virtual key codes come
 * from `Carbon/HIToolbox/Events.h`; Fn is 63.
 *
 * Right Control is not among them: no Mac keyboard has one, so offering it was
 * offering a key that could never be pressed.
 */
/**
 * `short` is the name the HUD prints beside the glyph. Command's glyph is the
 * most recognised symbol on the keyboard and says everything the word would,
 * so it is left to speak for itself. `side` tells the HUD which way to point:
 * these keys come in pairs, and which one is meant is the whole difference.
 */
const MAC_HOTKEY_BINDINGS = [
  { id: "fn", label: "Fn", glyph: "fn", short: "Fn", side: null, keyCode: 63 },
  { id: "right-command", label: "Right Command", glyph: "⌘", short: "", side: "right", keyCode: 54 },
  { id: "left-command", label: "Left Command", glyph: "⌘", short: "", side: "left", keyCode: 55 },
  { id: "right-option", label: "Right Option", glyph: "⌥", short: "Opt", side: "right", keyCode: 61 },
  { id: "left-option", label: "Left Option", glyph: "⌥", short: "Opt", side: "left", keyCode: 58 },
  { id: "right-shift", label: "Right Shift", glyph: "⇧", short: "Shift", side: "right", keyCode: 60 },
] as const;

export interface HotkeyBinding {
  readonly id: (typeof MAC_HOTKEY_BINDINGS)[number]["id"];
  readonly label: string;
  readonly glyph: string;
  readonly short: string;
  readonly side: "left" | "right" | null;
  readonly keyCode: number;
}
export type HotkeyBindingId = HotkeyBinding["id"] | "none";

/**
 * Windows keeps the same ids and key codes -- the helper maps them -- but the
 * keys are named for a PC keyboard: Command is Ctrl and Option is Alt. Fn
 * never reaches Windows, so it is not offered there.
 */
const WINDOWS_NAMES: Partial<Record<HotkeyBinding["id"], Pick<HotkeyBinding, "label" | "glyph" | "short">>> = {
  "right-command": { label: "Right Ctrl", glyph: "Ctrl", short: "" },
  "left-command": { label: "Left Ctrl", glyph: "Ctrl", short: "" },
  "right-option": { label: "Right Alt", glyph: "Alt", short: "" },
  "left-option": { label: "Left Alt", glyph: "Alt", short: "" },
};

export const IS_WINDOWS =
  typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent ?? "");

export const HOTKEY_BINDINGS: readonly HotkeyBinding[] = IS_WINDOWS
  ? MAC_HOTKEY_BINDINGS.filter(({ id }) => id !== "fn").map((binding) => ({
      ...binding,
      ...WINDOWS_NAMES[binding.id],
    }))
  : MAC_HOTKEY_BINDINGS;

export const DEFAULT_HOTKEY_ID: HotkeyBindingId = IS_WINDOWS ? "right-option" : "fn";

export function isHotkeyBindingId(value: unknown): value is HotkeyBindingId {
  return value === "none" || MAC_HOTKEY_BINDINGS.some(({ id }) => id === value);
}

export function getHotkeyBinding(id: HotkeyBindingId): HotkeyBinding | null {
  return HOTKEY_BINDINGS.find((binding) => binding.id === id) ?? null;
}

/**
 * The shortcut as the HUD's tooltip writes it: the glyph, then the name it is
 * usually spoken as -- "⌥ Opt". Fn is its own glyph, so it is not said twice,
 * and Command needs no word at all.
 */
export function hotkeyCaption(binding: HotkeyBinding): string {
  if (!binding.short) return binding.glyph;
  if (binding.glyph === binding.short.toLowerCase()) return binding.short;
  return `${binding.glyph} ${binding.short}`;
}

/**
 * The binding as a menu lists it: the glyph, then the name in full.
 *
 * The glyph is the same character the pill shows, so the two name the key the
 * same way. Fn's glyph is its name, so it is not printed twice.
 */
export function hotkeyMenuLabel(binding: HotkeyBinding): string {
  if (binding.glyph.toLowerCase() === binding.label.toLowerCase()) return binding.label;
  return `${binding.glyph}  ${binding.label}`;
}

/**
 * The key as a keycap prints it: the glyph, and an arrow for which side.
 *
 * The glyph alone cannot tell Left Option from Right Option, and they are
 * different keys -- pressing the wrong one does nothing at all, with no hint
 * as to why.
 */
export function hotkeyKeycap(binding: HotkeyBinding): string {
  const arrow = hotkeyArrow(binding);
  return arrow ? `${binding.glyph}${arrow}` : binding.glyph;
}

/** Points at the half of the keyboard the key is on; nothing for Fn, which is unpaired. */
export function hotkeyArrow(binding: HotkeyBinding): string {
  if (binding.side === "right") return "→";
  if (binding.side === "left") return "←";
  return "";
}

export function hotkeyKeyCode(id: HotkeyBindingId): number | null {
  return getHotkeyBinding(id)?.keyCode ?? null;
}

/** Maps a raw key code seen by the native helper back to a binding, for the recorder UI. */
export function hotkeyForKeyCode(keyCode: number): HotkeyBinding | null {
  return HOTKEY_BINDINGS.find((binding) => binding.keyCode === keyCode) ?? null;
}
