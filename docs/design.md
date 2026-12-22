# Design: the Rust version

This document describes how Speechify is put together and why. Every feature pull request updates it, so it always describes the current code.

## What exists

Hold Right Shift and speak. While the key is held, the microphone feeds a streaming speech model, and the words appear in the terminal as they are recognised. When you let go, the final text is pasted into the app you are in. Presses shorter than 300 ms are ignored. You can press the key again while the last dictation is still being written down: recording starts at once and the texts are pasted in the order you spoke them.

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
| `core` (`crates/core`) | The product. `Recognizer` loads a streaming model. A `Dictation` takes audio as it arrives and gives back a `Transcript` (settled and still-changing text), then the final text. `run` joins two threads: `listen` turns key events into recordings, and the calling thread writes each one down and pastes it. `Platform` and `Microphone` are the traits `core` needs from the computer, and `Feedback` is where it reports each `Event` (ready, heard, finished, cancelled, failed). |
| `os` (`crates/os`) | The desktop's side. `Desktop` implements `Platform` with `keys` (Right Shift going down and up, as events), `Microphone` (default input, mixed to mono, resampled to 16 kHz) and `Paster` (clipboard plus Ctrl+V or Cmd+V, then the old text back if nothing else was copied meanwhile). `Terminal` implements `Feedback`. |
| `speechify` (`apps/speechify`) | Reads the model path, loads the model, builds `Desktop` and `Terminal`, calls `core::run`. |
| `e2e` (`tests/e2e`) | Implements `Platform` and `Feedback` with recorded clips: a script presses the "key", plays the clip into the microphone and lets go, pastes are collected, and live updates are counted. A second suite presses the real key of the machine it runs on. |

`core` uses no other project. `os` uses only `core`. Nothing uses the app.

## Decisions

- **Interfaces split by job.** `Platform` is what dictation drives (key, microphone, paste). `Feedback` is who listens. The terminal is the only listener today; the bar, history and timing will be more listeners rather than more methods on `Platform`.
- **`core` owns its types.** `Transcript` and `Event` belong to `core`, and transcribe.cpp's own types stay inside `recognizer.rs`, so the rest of the program never depends on the speech library. That is where the audio→text stage will become swappable. Audio→audio stages will sit between the microphone and `Dictation::feed`, and text→text stages between `Dictation::finish` and the paste; each arrives with its first real use.
- **Errors are boxed and `Send + Sync`.** One error type is enough until a caller needs to react differently to different failures. Every failure (microphone, keys, clipboard) reaches `Feedback` as `Event::Failed` instead of being printed where it happened.
- **Rust 2024 edition, with workspace lints.** Clippy's warnings are errors in CI, and the extra lints are set once in the root `Cargo.toml` so editors see the same rules.
- **transcribe.cpp through its official `transcribe-cpp` crate.** It builds the C++ library from source, so there are no prebuilt binaries to fetch or track. The price is CMake and a C++ compiler at build time. The default CPU build targets older processors (no AVX2), which makes it about three times slower here than the prebuilt library the TypeScript version uses. Fix this with the crate's `dynamic-backends` feature before tuning speed.
- **Parakeet Unified 0.6B (Q8_0)** is the reference model: English, punctuated, and it streams with about two seconds of lookahead.
- **One CPU floor for every build.** Outside macOS, ggml tunes itself to the processor of the machine that builds it, so a build from a CI runner, or from a restored build cache, can crash with an illegal instruction on another processor; and simply turning that off leaves ggml with no vector instructions at all when Cargo drives CMake, which makes recognition far slower. `.cargo/config.toml` therefore pins x86-64-v3 (AVX2, FMA, F16C, BMI2, no AVX-512): Intel and AMD processors from about 2013 on. The flags do nothing on Apple silicon or other ARM processors. The crate's `dynamic-backends` feature, which picks the CPU code at runtime, is the step after this for speed and older processors.
- **Events, not polling.** Nothing asks whether the key is down. `os` has one thread that blocks until the system reports a key event, stamps it with the time and sends it on a channel; the microphone's callback does the same with audio. The only waits are for something to arrive. A press is judged by the times on its events, so it doesn't matter how busy the program is when they are read, and even the quickest tap is seen. Threads and channels are enough for this, so there is no async runtime.
- **Listening and writing down are separate threads.** `listen` (`listen.rs`) only waits for keys, so the microphone opens as soon as the key goes down, even while the model is still finishing the last dictation. Each press has its own channel of audio, which waits its turn; one thread writes the presses down, so pastes keep the order they were spoken in. A paste doesn't start while the key is down, because Right Shift would turn Ctrl+V into Ctrl+Shift+V: a text that is ready then is pasted when the key comes up.
- **Recording stops at the moment of release, not before it.** When the key comes up, the last tenth of a second of sound is still on its way through the sound system. The microphone stays open until a piece of audio captured after the release arrives (`Tail`), at most 300 ms, so the last word isn't cut. This happens on a short-lived thread, so the next press can open the microphone meanwhile.
- **Key events come from XInput2 on Linux and `handy-keys` elsewhere.** On X11, raw XInput2 events reach the app whatever window has the focus, include a lone Right Shift and cost nothing while no key is pressed; `x11rb` gives them without `unsafe`. On Windows (a low-level keyboard hook) and macOS (an event tap), `handy-keys` handles what is easy to get wrong, such as hooks lost over sleep and taps the system switches off. If macOS hides a release (while the Accessibility permission is off, say), the next ordinary keystroke shows that the key is up and ends the recording. If the listener itself ends, what was said is finished but not pasted, because nobody knows whether the key is still down. Its Windows hook thread wakes every 10 ms to see whether it should stop; it doesn't look at the keys then. It isn't used on Linux, where it reads `/dev/input` and needs extra permissions. Without the macOS Accessibility permission, the app stops at the start and says where to allow it.
- **Microphone at 16 kHz when the device offers it**, otherwise linear resampling. Linear resampling has no anti-aliasing filter; it is good enough for speech recognition for now.
- **moon over the Cargo workspace.** Every project inherits `lint` (rustfmt and clippy with warnings as errors) from `.moon/tasks/all.yml`. The app adds `build` and `run`. Only `e2e` has a `test` task, because end-to-end tests are the only tests: it builds in release mode and depends on `e2e:model`, which downloads the test model. `lint` and `build` are not cached by moon, because moon's hash only covers a project's own files and Cargo already rebuilds incrementally. Rust crates live in `crates/`, as in moon's own repository.
- **Test clips** are eight Svarah recordings (Indian English, CC BY 4.0). The test passes if every clip shows live text before release and the pasted text averages at most 15% word error rate against the human transcripts. A second test checks that the quickest tap is cancelled and pastes nothing, and a third presses the key again while the first dictation is still being finished: the second recording starts before the first paste, and both texts arrive in order. `e2e:keyboard` taps the real Right Shift 50 times and expects every press and release in order; CI runs it on Linux (under Xvfb), Windows and macOS. `e2e:model` downloads the pinned model and checks its hash first, so local runs and CI use the same file.

## Known gaps

- Wayland: global keys and pasting into other apps don't work. The app starts, but only sees the key while an X11 (XWayland) window has the focus. The desktop portal for global shortcuts may not accept a lone Right Shift.
- The microphone opens when the key goes down, so the first few milliseconds can be lost.
- Only text is restored to the clipboard after pasting.
