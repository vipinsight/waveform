/**
 * Every model the interface knows about, in the order the models page lists
 * them: Parakeet and Qwen first, then TinyASR's language packs, then Whisper
 * lightest-first within each group.
 *
 * Whisper fills most of it because whisper.cpp is linked into the app, so each
 * size and quantization of it is a model the app can fetch by itself.
 *
 * src-tauri/src/model_server.rs holds the same ids in the same order, and
 * carries what actually runs them: an engine, a weight source, a download, and
 * the memory each one wants. `speech-model-registry.test.ts` compares the two
 * lists, because nothing else would notice them drifting apart.
 *
 * One name per model, matching Rust's `short_label`. There used to be a second,
 * longer one here, which is how the same model came to be called "Parakeet
 * 0.6B" on one page and "NVIDIA Parakeet TDT 0.6B v3" on another.
 */
export const SPEECH_MODELS = [
  {
    id: "parakeet-tdt-0.6b-v3",
    label: "Parakeet 0.6B",
    modelId: "nvidia/parakeet-tdt-0.6b-v3",
    engine: "nemo",
  },
  {
    id: "qwen3-asr-0.6b",
    label: "Qwen3-ASR 0.6B",
    modelId: "Qwen/Qwen3-ASR-0.6B",
    engine: "qwen",
  },
  // A TinyASR pack hears only its own few languages, so each says which.
  // Auto-detect picks among them.
  {
    id: "tinyasr-en-ru-uk",
    label: "TinyASR · English, Russian, Ukrainian",
    modelId: "en-ru-uk.tzf.gz",
    engine: "tinyasr",
    languages: ["en", "ru", "uk"],
  },
  {
    id: "tinyasr-en-es-it-pt",
    label: "TinyASR · English, Spanish, Italian, Portuguese",
    modelId: "en-es-it-pt.tzf.gz",
    engine: "tinyasr",
    languages: ["en", "es", "it", "pt"],
  },
  {
    id: "tinyasr-fr-de",
    label: "TinyASR · French, German",
    modelId: "fr-de.tzf.gz",
    engine: "tinyasr",
    languages: ["fr", "de"],
  },
  {
    id: "tinyasr-hi-mr-ur",
    label: "TinyASR · Hindi, Marathi, Urdu",
    modelId: "hi-mr-ur.tzf.gz",
    engine: "tinyasr",
    languages: ["hi", "mr", "ur"],
  },
  { id: "whisper-cpp-tiny", label: "Whisper Tiny", modelId: "ggml-tiny.bin", engine: "whisper-cpp" },
  { id: "whisper-cpp-base", label: "Whisper Base", modelId: "ggml-base.bin", engine: "whisper-cpp" },
  { id: "whisper-cpp-small", label: "Whisper Small", modelId: "ggml-small.bin", engine: "whisper-cpp" },
  {
    id: "whisper-cpp-small-q5",
    label: "Whisper Small · Q5",
    modelId: "ggml-small-q5_1.bin",
    engine: "whisper-cpp",
  },
  {
    id: "whisper-cpp-medium",
    label: "Whisper Medium",
    modelId: "ggml-medium.bin",
    engine: "whisper-cpp",
  },
  {
    id: "whisper-cpp-medium-q5",
    label: "Whisper Medium · Q5",
    modelId: "ggml-medium-q5_0.bin",
    engine: "whisper-cpp",
  },
  {
    id: "whisper-cpp-large-v3-turbo",
    label: "Whisper Large v3 Turbo",
    modelId: "ggml-large-v3-turbo.bin",
    engine: "whisper-cpp",
  },
  {
    id: "whisper-cpp-large-v3-turbo-q5",
    label: "Whisper Large v3 Turbo · Q5",
    modelId: "ggml-large-v3-turbo-q5_0.bin",
    engine: "whisper-cpp",
  },
  {
    id: "whisper-cpp-large-v3-q5",
    label: "Whisper Large v3 · Q5",
    modelId: "ggml-large-v3-q5_0.bin",
    engine: "whisper-cpp",
  },
  {
    id: "whisper-cpp-large-v3",
    label: "Whisper Large v3",
    modelId: "ggml-large-v3.bin",
    engine: "whisper-cpp",
  },
  {
    id: "whisper-cpp-tiny-en",
    label: "Whisper Tiny · English",
    modelId: "ggml-tiny.en.bin",
    engine: "whisper-cpp",
  },
  {
    id: "whisper-cpp-base-en",
    label: "Whisper Base · English",
    modelId: "ggml-base.en.bin",
    engine: "whisper-cpp",
  },
  {
    id: "whisper-cpp-small-en",
    label: "Whisper Small · English",
    modelId: "ggml-small.en.bin",
    engine: "whisper-cpp",
  },
  {
    id: "whisper-cpp-medium-en",
    label: "Whisper Medium · English",
    modelId: "ggml-medium.en.bin",
    engine: "whisper-cpp",
  },
] as const;

export type SpeechModelDefinition = (typeof SPEECH_MODELS)[number];
export type SpeechModelId = SpeechModelDefinition["id"];
export type SpeechEngine = SpeechModelDefinition["engine"];

/**
 * What a fresh install starts on, and what an unrecognised stored id falls
 * back to. `DEFAULT_MODEL_ID` in model_server.rs is the same choice.
 *
 * Named rather than "the first entry", because the table is ordered for the
 * models page to read, not by recommendation. Parakeet is the setup wizard's
 * The English TinyASR pack: the wizard fetches it on a first run in English,
 * so skipping the wizard lands on weights that are likely already on the
 * disk. Parakeet was the answer here before TinyASR, Large v3 Turbo · Q5
 * before Parakeet could be installed without a terminal, and Small before
 * that.
 *
 * Settings files store the model they were written with, so an existing user
 * keeps theirs; this only reaches a new install or an unrecognised id.
 * Kept equal to `defaultSpeechModelFor("en")` by a test.
 */
export const DEFAULT_SPEECH_MODEL_ID: SpeechModelId = "tinyasr-en-ru-uk";

/**
 * The TinyASR pack a first run starts on for a speech language, or `null`
 * where no pack is the default and the wizard's ladder still chooses.
 *
 * English (and detection) gets the English pack, Hindi the Hindi one. Both
 * are about 35 MB and fit any Mac. Hinglish is left to the ladder: no pack
 * has English and Hindi together, so mixed sentences need Whisper or Qwen.
 */
export function defaultSpeechModelFor(language: string): SpeechModelId | null {
  if (language === "hi") return "tinyasr-hi-mr-ur";
  if (language === "" || language === "en") return "tinyasr-en-ru-uk";
  return null;
}

/**
 * The TinyASR pack to offer someone who updated while on another model, or
 * `null` when there is nothing to offer.
 *
 * Only where a pack is the default for their speech language (English or
 * Hindi): the other packs are not, and no pack hears Hinglish. Someone
 * already on any TinyASR pack picked it, so they are left alone.
 */
export function tinyAsrOfferFor(
  modelId: SpeechModelId,
  language: string,
): SpeechModelId | null {
  if (getSpeechModel(modelId).engine === "tinyasr") return null;
  return defaultSpeechModelFor(language);
}

export function isSpeechModelId(value: unknown): value is SpeechModelId {
  return SPEECH_MODELS.some(({ id }) => id === value);
}

export function getSpeechModel(id: SpeechModelId): SpeechModelDefinition {
  const model = SPEECH_MODELS.find((candidate) => candidate.id === id);
  if (!model) throw new Error(`Unknown speech model: ${id}`);
  return model;
}
