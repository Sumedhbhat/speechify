# Design: the Rust version

This document describes how Speechify is put together and why. Every feature pull request updates it, so it always describes the current code.

## What exists

Hold Right Shift and speak. While the key is held, the microphone feeds a streaming speech model, and the words appear in the terminal as they are recognised. When you let go, the final text is pasted into the app you are in. Presses shorter than 300 ms are ignored.

## Principles

- **Streaming only.** Audio goes into the model while you are still speaking. There is no record-then-transcribe path. A model that cannot stream is refused when it loads.
- **The logic lives in `core`.** The program does nothing but start `core`. Anything that touches the computer (keys, microphone, clipboard, screen) is behind an interface that `core` defines and `os` implements.
- **End-to-end tests only.** One scenario test plays recorded speech through the real dictation loop and the real model. There are no per-function tests.
- **One place for each fact.** Dependency versions (pinned exactly, at least 14 days old), lint levels, the Rust edition and the crate paths live once in the root `Cargo.toml`. The test model's address and hash live once in `tests/e2e/model.json`.

## Layers

```
apps/speechify  ──▶  core  ◀──  os
                      ▲
tests/e2e  ───────────┘
```

| Project | Role |
| --- | --- |
| `core` (`crates/core`) | The product. `Recognizer` loads a streaming model. A `Dictation` takes audio as it arrives and gives back a `Transcript` (settled and still-changing text), then the final text. `dictate` runs one key press from start to paste; `run` waits for presses forever. `Platform` and `Recording` are the traits `core` needs from the computer, and `Feedback` is where it reports each `Event` (ready, heard, finished, cancelled, failed). |
| `os` (`crates/os`) | The desktop's side. `Desktop` implements `Platform` with `Keys` (is Right Shift down), `Microphone` (default input, mixed to mono, resampled to 16 kHz) and `Paster` (clipboard plus Ctrl+V or Cmd+V, then the old text back if nothing else was copied meanwhile). `Terminal` implements `Feedback`. |
| `speechify` (`apps/speechify`) | Reads the model path, loads the model, builds `Desktop` and `Terminal`, calls `core::run`. |
| `e2e` (`tests/e2e`) | Implements `Platform` and `Feedback` with recorded clips: the "key" stays down until the clip has been played into the microphone, pastes are collected, and live updates are counted. |

`core` uses no other project. `os` uses only `core`. Nothing uses the app.

## Decisions

- **Interfaces split by job.** `Platform` is what dictation drives (key, microphone, paste). `Feedback` is who listens. The terminal is the only listener today; the bar, history and timing will be more listeners rather than more methods on `Platform`.
- **`core` owns its types.** `Transcript` and `Event` belong to `core`, and transcribe.cpp's own types stay inside `recognizer.rs`, so the rest of the program never depends on the speech library. That is where the audio→text stage will become swappable. Audio→audio stages will sit between the microphone and `Dictation::feed`, and text→text stages between `Dictation::finish` and the paste; each arrives with its first real use.
- **Errors are boxed and `Send + Sync`.** One error type is enough until a caller needs to react differently to different failures. Every failure (microphone, keys, clipboard) reaches `Feedback` as `Event::Failed` instead of being printed where it happened.
- **Rust 2024 edition, with workspace lints.** Clippy's warnings are errors in CI, and the extra lints are set once in the root `Cargo.toml` so editors see the same rules.
- **transcribe.cpp through its official `transcribe-cpp` crate.** It builds the C++ library from source, so there are no prebuilt binaries to fetch or track. The price is CMake and a C++ compiler at build time. The default CPU build targets older processors (no AVX2), which makes it about three times slower here than the prebuilt library the TypeScript version uses. Fix this with the crate's `dynamic-backends` feature before tuning speed.
- **Parakeet Unified 0.6B (Q8_0)** is the reference model: English, punctuated, and it streams with about two seconds of lookahead.
- **One CPU floor for every build.** Outside macOS, ggml tunes itself to the processor of the machine that builds it, so a build from a CI runner, or from a restored build cache, can crash with an illegal instruction on another processor; and simply turning that off leaves ggml with no vector instructions at all when Cargo drives CMake, which makes recognition far slower. `.cargo/config.toml` therefore pins x86-64-v3 (AVX2, FMA, F16C, BMI2, no AVX-512): Intel and AMD processors from about 2013 on. The flags do nothing on Apple silicon or other ARM processors. The crate's `dynamic-backends` feature, which picks the CPU code at runtime, is the step after this for speed and older processors.
- **A polling loop, not async.** `core` checks the key every 15 ms and feeds the model whenever 100 ms of audio has built up. This is the simplest thing that works. Revisit it when the Tauri app needs a UI thread.
- **Microphone at 16 kHz when the device offers it**, otherwise linear resampling. Linear resampling has no anti-aliasing filter; it is good enough for speech recognition for now.
- **moon over the Cargo workspace.** Every project inherits `lint` (rustfmt and clippy with warnings as errors) from `.moon/tasks/all.yml`. The app adds `build` and `run`. Only `e2e` has a `test` task, because end-to-end tests are the only tests: it builds in release mode and depends on `e2e:model`, which downloads the test model. `lint` and `build` are not cached by moon, because moon's hash only covers a project's own files and Cargo already rebuilds incrementally. Rust crates live in `crates/`, as in moon's own repository.
- **Test clips** are eight Svarah recordings (Indian English, CC BY 4.0). The test passes if every clip shows live text before release and the pasted text averages at most 15% word error rate against the human transcripts. A second test checks that a short tap is cancelled and pastes nothing. `e2e:model` downloads the pinned model and checks its hash first, so local runs and CI use the same file.

## Known gaps

- Wayland: global keys and pasting into other apps don't work.
- The microphone opens when the key goes down, so the first few milliseconds can be lost.
- Only text is restored to the clipboard after pasting.
