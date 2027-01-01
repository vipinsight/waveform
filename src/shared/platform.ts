/**
 * Which desktop the renderer is running on, and the words that change with it.
 *
 * Read from the user agent because the renderer has no other way to ask
 * before the host answers, and the first paint already names the machine.
 * Node (the tests) has no navigator, so it reads as the Mac.
 */
export const IS_WINDOWS =
  typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent ?? "");

/** "this Mac" or "this PC", for "the audio stays on …". */
export const THIS_DEVICE = IS_WINDOWS ? "this PC" : "this Mac";

/** The system, for "anywhere in …". */
export const OS_NAME = IS_WINDOWS ? "Windows" : "macOS";
