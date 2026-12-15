# Design: the Rust version

This document describes how Speechify is put together and why. Every feature pull request updates it, so it always describes the current code.

## What exists

Hold Right Shift and speak. While the key is held, the microphone feeds a streaming speech model, and the words appear in the terminal as they are recognised. When you let go, the final text is pasted into the app you are in. Presses shorter than 300 ms are ignored.

## Principles

- **Streaming only.** Audio goes into the model while you are still speaking. There is no record-then-transcribe path. A model that cannot stream is refused when it loads.
- **The logic lives in `core`.** The program does nothing but start `core`. Anything that touches the computer (keys, microphone, clipboard, screen) is behind an interface that `core` defines and `os` implements.
- **End-to-end tests only.** One scenario test plays recorded speech through the real dictation loop and the real model. There are no per-function tests.
- **Dependencies are pinned exactly**, once, in the root `Cargo.toml`, and only to releases at least 14 days old.

## Layers

```
apps/speechify  ──▶  core  ◀──  os
                      ▲
tests/e2e  ───────────┘
```

| Project | Role |
| --- | --- |
| `core` (`packages/core`) | The product. `Recognizer` loads a streaming model. A `Dictation` takes audio as it arrives and gives back the settled and still-changing text, then the final text. `dictate` runs one key press from start to paste; `run` waits for presses forever. `Platform` and `Recording` are the traits `core` needs from the computer, and `Event` is what it reports (ready, heard, finished, failed). |
| `os` (`packages/os`) | The desktop's implementation of `Platform`, called `Desktop`. It holds `Keys` (is Right Shift down), `Microphone` (default input, mixed to mono, resampled to 16 kHz), `Paster` (clipboard plus Ctrl+V or Cmd+V, then the old text back) and the terminal display. |
| `speechify` (`apps/speechify`) | Reads the model path, loads the model, builds `Desktop`, calls `core::run`. |
| `e2e` (`tests/e2e`) | Implements `Platform` with recorded clips: the "key" stays down until the clip has been played into the microphone, and pastes are collected. |

`core` uses no other project. `os` uses only `core`. Nothing uses the app.

## Decisions

- **transcribe.cpp through its official `transcribe-cpp` crate.** It builds the C++ library from source, so there are no prebuilt binaries to fetch or track. The price is CMake and a C++ compiler at build time. The default CPU build targets older processors (no AVX2), which makes it about three times slower here than the prebuilt library the TypeScript version uses. Fix this with the crate's `dynamic-backends` feature before tuning speed.
- **Parakeet Unified 0.6B (Q8_0)** is the reference model: English, punctuated, and it streams with about two seconds of lookahead.
- **A polling loop, not async.** `core` checks the key every 15 ms and feeds the model whenever 100 ms of audio has built up. This is the simplest thing that works. Revisit it when the Tauri app needs a UI thread.
- **Microphone at 16 kHz when the device offers it**, otherwise linear resampling. Linear resampling has no anti-aliasing filter; it is good enough for speech recognition for now.
- **moon over the Cargo workspace.** Every project inherits `lint` (rustfmt and clippy with warnings as errors) from `.moon/tasks/all.yml`. The app adds `build` and `run`. Only `e2e` has a `test` task, because end-to-end tests are the only tests: it builds in release mode and depends on `e2e:model`, which downloads the test model.
- **Test clips** are eight Svarah recordings (Indian English, CC BY 4.0). The test passes if the pasted text averages at most 15% word error rate against the human transcripts. `e2e:model` downloads the pinned model and checks its hash first, so local runs and CI use the same file.

## Known gaps

- Wayland: global keys and pasting into other apps don't work.
- The microphone opens when the key goes down, so the first few milliseconds can be lost.
- Only text is restored to the clipboard after pasting.
