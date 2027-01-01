# <img src="icons/waveform-icon.png" alt="" width="48" height="48" align="absmiddle"> Waveform

A free ASR tool for macOS, with a Windows beta, running open-source speech
models on your own machine.

**Light enough for a low-memory Mac.** The default speech model, TinyASR, is
a 33 MB download and peaks at about 200 MB of memory while it transcribes:
roughly a quarter of what Parakeet or Whisper Large v3 Turbo need. Dictation
no longer has to compete with your browser for RAM.
[Measured figures](#lighter-default-speech-model).

<p align="center">
  <img src="docs/screenshots/demo.gif" width="600" alt="Holding the shortcut, speaking, and the words being typed into a chat box in another app">
</p>

<p>
  <img src="docs/screenshots/transcripts.png" width="49%" alt="Waveform's Transcripts page, with the speech model running on this Mac and recent dictations listed by time">
  <img src="docs/screenshots/dictation.png" width="49%" alt="Waveform's Dictation page, with Right Option chosen as the key to hold and the microphone setting below it">
</p>

## What it does

Hold a shortcut, speak, and release to insert text into the focused app.
Waveform combines a Tauri desktop app, a native macOS helper, and local speech
engines. No account or subscription is required.

- **Local transcription:** whisper.cpp is linked into the app, so every Whisper
  size downloads and runs with nothing else installed. Parakeet and Qwen3-ASR
  install from the Models page the same way (Qwen needs Python 3 on the Mac).
  New installs start on Telegram's TinyASR, a 32–35 MB language pack that runs
  on the CPU; see [Lighter default speech model](#lighter-default-speech-model).
- **Dictation controls:** hold to speak, double-tap to lock, and Escape to cancel.
- **Menu bar and Wave Bar:** keep dictation available while working in other apps.
- **Optional AI Polish:** tidy dictated or selected text with a small model
  downloaded onto your Mac, or with a hosted model through OpenRouter.

Apple Silicon and macOS 13 or newer are required on a Mac. A Windows 10/11 (x64)
build is in beta; see [Windows (beta)](#windows-beta). Intel Macs and Linux are
not supported.

## Install

Download the disk image from [the latest release](https://github.com/vipinsight/waveform/releases/latest)
and drag Waveform to Applications. Official release builds are signed and notarised.
If no release is available yet, follow the [source build guide](docs/building.md).

On first launch, **Settings → Setup** asks for the three things macOS will not
grant on Waveform's behalf: the microphone, permission to see your key while
another app is focused, and permission to type the text back.

Needs an Apple Silicon Mac on macOS 13 or newer.

### Windows (beta)

Download `Waveform-<version>-x64-setup.exe` from the same release and run it.
It installs for your user only and needs no administrator rights. The installer
is not code-signed yet, so Windows SmartScreen warns the first time: choose
**More info → Run anyway**.

Hold **Right Alt** to dictate (Ctrl and Shift are in the key picker; Windows
has no Fn key to watch). Text goes in through the clipboard and Ctrl+V, and the
clipboard is put back afterwards. Speech and polish models run on the CPU.

Not in the beta yet:

- Meetings record the microphone only, not what the computer plays.
- Importing an audio file to transcribe.
- Parakeet and Qwen3-ASR speech models (Whisper and TinyASR work).
- Polishing a selection when nothing is selected: select the text first.

## How it works

```mermaid
flowchart TD
    key["You hold a key in any app"] --> listen["Waveform listens,<br/>splitting at your pauses"]
    listen --> speech["A speech model on your Mac transcribes it<br/>TinyASR, Whisper, Parakeet or Qwen3-ASR"]
    speech --> polish{"AI Polish?"}
    selected["You select text and press<br/>the polish shortcut"] --> polish
    polish -- "off" --> typed["The text is typed back<br/>where you were working"]
    polish -- "on this Mac" --> local["Qwen3 on your Mac<br/>through llama.cpp"]
    polish -. "OpenRouter" .-> hosted["A hosted model<br/>leaves your Mac, text only"]
    local --> typed
    hosted -.-> typed

    classDef offMac stroke-dasharray: 5 5
    class hosted offMac
```

Speech and polish both run on the Mac: the speech model and a downloaded Qwen3
polish model are local files, run in the app. Only choosing OpenRouter for AI
Polish sends anything off the Mac, and then it is text, never audio. Model
downloads and update checks also use the network; see [Privacy](#privacy).

## Lighter default speech model

New installs now start on TinyASR's English pack (English, Russian,
Ukrainian), or on its Hindi pack (Hindi, Marathi, Urdu) when the speech
language is Hindi. It uses far less memory than the earlier defaults:

| Default | Model | Short phrase (2.8 s) | Long piece (25 s) |
| --- | --- | --- | --- |
| Now | TinyASR · English, Russian, Ukrainian | 114 MB | 202 MB |
| Before | Parakeet 0.6B (`nemo-speech`, Metal) | 783 MB | 795 MB |
| Before Parakeet | Whisper Large v3 Turbo · Q5 (whisper.cpp, Metal) | 707 MB | 709 MB |

Each figure is the peak memory footprint of one process that loaded the model
and transcribed one clip, on an M1 Pro with 16 GB running macOS 27.3: a
2.8-second dictation, and 25 seconds of an AMI meeting recording. 25 seconds
is the longest piece the app hands an engine at once; dictation is cut at 15 s
and meetings at 25 s. TinyASR and Whisper were measured with `/usr/bin/time -l`,
Parakeet's `nemo-speech serve` with `footprint`. This is the speech model
alone: the app's own window, and AI Polish when it runs a local model, add
their own memory on top.

Existing installs keep the model they already have. After updating, someone on
a heavier model whose speech language is English or Hindi sees a banner at the
top of the main window that offers to download the pack and switch; their old
model stays on disk, so they can switch back from the Models page. The new
default applies to new installs, and to anyone who never finished setup. Hinglish still needs
Whisper or Qwen3-ASR, because no TinyASR pack has English and Hindi together.

## A few things worth knowing

- **Insert into the focused app.** Works with standard editable text fields;
  secure fields and apps that restrict synthetic input may behave differently.
- **Open models, switchable.** Every size of
  [Whisper](https://github.com/ggml-org/whisper.cpp) — Tiny through Large v3,
  quantized or not, multilingual or English-only — runs inside the app and needs
  nothing installed; the Models section marks the one that fits the memory your
  Mac has. Pressing **Download** fetches its weights, and for an installed copy
  of the app that is the whole story.
  [Parakeet](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) and
  [Qwen3-ASR](https://huggingface.co/Qwen/Qwen3-ASR-0.6B) install from the same
  button (Qwen needs Python 3 on the Mac), and so do four
  [TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) language packs.
  [Models](docs/models.md) has the details.
- **Polish without an account.** AI Polish can run
  [Qwen3](https://huggingface.co/Qwen/Qwen3-0.6B) (0.6B up to 14B),
  [Gemma 4 12B](https://huggingface.co/google/gemma-4-12b-it) or
  [gpt-oss-20b](https://huggingface.co/openai/gpt-oss-20b) on your Mac
  through llama.cpp, downloaded from the AI Polish section the same way a speech
  model is. An OpenRouter key remains an option for the times a bigger model
  reads a passage better.
- **It waits until you finish.** Text arrives when you stop speaking, so a
  sentence never lands half-written somewhere.
- **It lives in the menu bar.** Closing the window does not quit it, and
  dictation keeps working with nothing on screen.

## Privacy

Your voice is heard and transcribed entirely on your own Mac. It is not
uploaded, and there is no server to upload it to.

Network activity includes:

- **AI Polish set to OpenRouter**, when you request it, sends text through
  OpenRouter to your selected model. OpenRouter and the model provider's privacy
  and retention terms apply. Set to run on this Mac, it sends nothing: the model
  is downloaded once and then runs here. Meeting summaries go through
  OpenRouter only when no local model has been downloaded.
- **Model and optional runtime downloads**, during setup or model installation.
- **The update check**, which you can switch off in **Settings → General**.

## Build from source

Install the [toolchain prerequisites](docs/building.md#toolchain), then:

```sh
git clone https://github.com/vipinsight/waveform.git
cd waveform
pnpm install --frozen-lockfile
WAVEFORM_SIGN_TEAM=YOURTEAMID pnpm app
```

Use your own Apple development team/certificate for the local app. Typechecking,
unit tests, and the frontend/helper build do not require distribution credentials.
See [Contributing](CONTRIBUTING.md) for the first-PR workflow.

## Docs

- [Using Waveform](docs/using.md) — gestures, trigger keys, AI Polish, updates
- [Building](docs/building.md) — toolchain, signing, running from source
- [Architecture](docs/architecture.md) — how the pieces fit
- [Models](docs/models.md) — how a model id becomes a running engine
- [Updates](docs/updates.md) — how a release reaches an installed copy
- [Releasing](docs/releasing.md) — maintainer build, review, and publish checklist
- [Support](SUPPORT.md) · [Security](SECURITY.md) · [Code of conduct](CODE_OF_CONDUCT.md)

## Contributing

Issues and pull requests are welcome — [CONTRIBUTING.md](CONTRIBUTING.md) has
what you need to get building.

One thing before a large one: Waveform's premise is that audio stays on your
Mac. A change that sends audio anywhere is not a feature this app can take,
however good it is. Text is different.

## License

Waveform's source code is available under the [MIT License](LICENSE).
Third-party dependencies, speech runtimes, model weights, and third-party assets
remain subject to their own licenses. [NOTICE](NOTICE) carries the attribution
that bundled third-party material requires.

## Support

Waveform is free. If it saved you some typing, you can
[buy me a coffee](https://buymeacoffee.com/vip_iny).
