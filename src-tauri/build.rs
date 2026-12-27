fn main() {
    // whisper-rs and llama-cpp-2 each vendor a static ggml. Apple's linker
    // takes the first copy of each symbol; MSVC's refuses the second. They
    // are the same library, so let it keep the first one too.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/FORCE:MULTIPLE");
    }
    tauri_build::build()
}
