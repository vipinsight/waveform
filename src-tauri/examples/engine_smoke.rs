//! Loads each in-process speech engine and runs one transcription through it,
//! so CI can tell whether they run at all on its platform.
//!
//!     WAVEFORM_TINYASR_DIR=DIR WAVEFORM_WHISPER_CPP_DIR=DIR \
//!       cargo run --release --example engine_smoke -- en-ru-uk.tzf.gz ggml-tiny.en.bin
//!
//! The audio is three seconds of a quiet tone: what comes back does not
//! matter, only that the load and the pass finish without the process dying.

use waveform_lib::{tinyasr, whisper_cpp};

fn main() {
    let mut args = std::env::args().skip(1);
    let pack = args.next().expect("a TinyASR pack file");
    let whisper = args.next();

    let audio: Vec<f32> = (0..48_000)
        .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 16_000.0).sin() * 0.05)
        .collect();

    let models = tinyasr::load(&pack).expect("TinyASR loads");
    println!("TinyASR loaded {pack}");
    let text = tinyasr::transcribe(&models, &audio, "auto").expect("TinyASR transcribes");
    println!("TinyASR heard {:?}", text);

    if let Some(file) = whisper {
        let context = whisper_cpp::load(&file).expect("Whisper loads");
        println!("Whisper loaded {file}");
        let text = whisper_cpp::transcribe(&context, &audio, "en", "").expect("Whisper transcribes");
        println!("Whisper heard {:?}", text);
    }
    println!("engines ok");
}
