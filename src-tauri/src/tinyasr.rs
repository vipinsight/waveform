//! Telegram's TinyASR, linked into this process like whisper.cpp.
//!
//! A model here is a language pack -- one `.tzf` recognizer covering a handful
//! of related languages, 30 to 40 MB -- plus Silero VAD, which every pack
//! shares. Both arrive gzipped from Hugging Face and are kept that way on disk,
//! so the checksum the download checks is Hugging Face's own; they are
//! unpacked in memory when the model loads, which is a few tens of megabytes
//! for a moment.
//!
//! It runs on the CPU only. There is no Metal path, and at this size none is
//! needed: the project quotes well over 100x realtime on Apple Silicon.

use flate2::read::GzDecoder;
use std::io::Read;
use std::path::PathBuf;

/// What TinyASR wants, and the only rate it takes.
pub const SAMPLE_RATE: u32 = ::tinyasr::SAMPLE_RATE;

/// The voice activity model every pack is loaded with.
pub const VAD_FILE: &str = "silero_vad.onnx.gz";

/// Where the packs and the VAD file live.
pub fn weights_dir() -> Option<PathBuf> {
    crate::paths::tinyasr_dir()
}

pub fn weights_path(file: &str) -> Option<PathBuf> {
    weights_dir().map(|dir| dir.join(file))
}

/// Loads a pack and the VAD. Blocking; belongs on a worker thread.
pub fn load(pack: &str) -> Result<::tinyasr::Models, String> {
    let asr = read_gz(pack)?;
    let vad = read_gz(VAD_FILE)?;
    let mut models = ::tinyasr::Models::load(::tinyasr::Files { asr: &asr, vad: &vad })
        .map_err(|error| format!("Could not load {pack}: {error}"))?;
    models.set_threads(threads());
    Ok(models)
}

fn read_gz(file: &str) -> Result<Vec<u8>, String> {
    let path = weights_path(file).ok_or("Could not work out where TinyASR's weights live.")?;
    let compressed = std::fs::read(&path).map_err(|_| {
        format!(
            "{} is missing. Download it from the Models section, then try again.",
            path.display()
        )
    })?;
    let mut bytes = Vec::new();
    GzDecoder::new(compressed.as_slice())
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not unpack {file}: {error}"))?;
    Ok(bytes)
}

/// The performance cores, which is what the project recommends on Apple
/// Silicon: spilling onto the efficiency cores makes a pass slower, not
/// faster, because every step waits on the slowest thread.
fn threads() -> usize {
    let performance = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.perflevel0.physicalcpu"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .and_then(|text| text.trim().parse::<usize>().ok());
    performance
        .or_else(|| std::thread::available_parallelism().ok().map(|n| n.get() / 2))
        .unwrap_or(1)
        .clamp(1, 8)
}

/// The language to recognize in.
///
/// TinyASR takes exactly one, from the pack's own list. The setting's language
/// is used when the pack has it; otherwise -- auto-detect, or a language this
/// pack does not cover -- the pack's first language, which is the one it is
/// named after.
pub fn pick_language(models: &::tinyasr::Models, setting: &str) -> String {
    let langs = models.langs();
    let wanted = setting.trim();
    let matches = |code: &str| {
        code.eq_ignore_ascii_case(wanted)
            || code
                .split(['-', '_'])
                .next()
                .is_some_and(|base| base.eq_ignore_ascii_case(wanted))
    };
    if !wanted.is_empty() {
        if let Some(code) = langs.iter().find(|code| matches(code)) {
            return code.to_string();
        }
    }
    langs.first().map(|code| code.to_string()).unwrap_or_default()
}

/// One phrase, as a finished recording.
///
/// `audio` is 16 kHz mono. `prompt` is the same text whisper.cpp is primed
/// with; TinyASR takes it as context and biases towards the rare words in it,
/// filtering out the common ones itself, so the user's dictionary terms get a
/// lift and the carried context does no harm.
pub fn transcribe(
    models: &::tinyasr::Models,
    audio: &[f32],
    language: &str,
    prompt: &str,
) -> Result<String, String> {
    let language = pick_language(models, language);
    let mut transcription =
        ::tinyasr::Transcription::new(models, &language, ::tinyasr::DEFAULT_BEAM)?;
    if !prompt.trim().is_empty() {
        transcription.set_context(&[(prompt, 1.0)], 0.0);
    }
    transcription.push(audio);
    transcription.finish();
    let mut text = String::new();
    for piece in transcription {
        append_words(&mut text, &piece);
    }
    Ok(text.trim().to_string())
}

/// Writes words out, with a space before each unless it joins the last one.
fn append_words(text: &mut String, words: &[::tinyasr::Word]) {
    for word in words {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(word.text.trim());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> ::tinyasr::Word {
        ::tinyasr::Word { text: text.into(), start: 0.0, end: 0.0, join }
    }

    #[test]
    fn words_are_spaced_unless_they_join() {
        let mut text = String::new();
        append_words(&mut text, &[word("Hello,", false), word("world.", false)]);
        append_words(&mut text, &[word("你", false), word("好", true)]);
        assert_eq!(text, "Hello, world. 你好");
    }
}
