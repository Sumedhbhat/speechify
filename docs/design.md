# Design: the Rust version

This document describes how Speechify is put together and why. Every feature pull request updates it, so it always describes the current code.

## What exists

Speechify is a desktop app with a tray icon and a small status window. On first start it downloads the speech model and checks its hash. Then you hold Right Shift and speak: the microphone feeds a streaming speech model while the key is held, the window shows the words as they are recognised, and when you let go the final text is pasted into the app you are in. Presses shorter than 300 ms are cancelled. You can press the key again while the last dictation is still being written down: recording starts at once and the texts are pasted in the order you spoke them. Closing the window hides it; the tray menu shows it again or quits.

## Principles

- **Streaming only.** Audio goes into the model while you are still speaking. There is no record-then-transcribe path. The app only loads the pinned reference model, which streams.
- **The logic lives in `core`.** The app does nothing but start `core` and show what it reports. Anything that touches the computer (keys, microphone, clipboard) is behind an interface that `core` defines and `os` implements.
- **End-to-end tests only.** Scenario tests play recorded speech through the real dictation loop and the real model, and Playwright drives the real window. There are no per-function tests.
- **One place for each fact.** Dependency versions (pinned exactly, at least 14 days old), lint levels, the Rust edition and the crate paths live once in the root `Cargo.toml`. The model's address and hash live once in `crates/core/model.json`. The event types the window receives are written once, in Rust, and generated for TypeScript.

## Layers

```
apps/speechify ──▶ core ◀── os
      │             ▲
      └─▶ os        └── tests/e2e
packages/ui ◀── tests/ui
(the window, served by apps/speechify)
```

| Project | Role |
| --- | --- |
| `core` (`crates/core`) | The product. `start` downloads the reference model if needed (`ModelFile`), loads it, and runs dictation forever. `Recognizer` loads a streaming model; a `Dictation` takes audio as it arrives and gives back a `Transcript`, then the final text. `run` joins two threads: `listen` turns key events into recordings, and the calling thread writes each one down and pastes it. `Platform` and `Microphone` are the traits `core` needs from the computer, and `Feedback` is where it reports each `Event`. |
| `os` (`crates/os`) | The desktop's side. `Desktop` implements `Platform` with `keys` (Right Shift going down and up, as events), `Microphone` (default input, mixed to mono, resampled to 16 kHz) and `Paster` (clipboard plus Ctrl+V or Cmd+V, then the old text back if nothing else was copied meanwhile). |
| `speechify` (`apps/speechify`) | The Tauri shell: the window, the tray, single-instance, and one thread that runs `core::start`. Its `Feedback` forwards every event to the window and remembers the latest status and dictation for a window that opens later. |
| `ui` (`packages/ui`) | The window, in React. It replays what happened before it opened, then follows events. A reducer turns events into what to show. |
| `e2e` (`tests/e2e`) | Implements `Platform` and `Feedback` with recorded clips: a script presses the "key", plays the clip into the microphone and lets go, pastes are collected, and live updates are counted. A second suite presses the real key of the machine it runs on. |
| `ui-e2e` (`tests/ui`) | Playwright against the window. Tauri's own `mockIPC` is bundled once and injected before the page loads; the test drives it with numbered events. |

`core` uses no other project. `os` uses only `core`. Nothing uses the app.

## Decisions

- **Interfaces split by job.** `Platform` is what dictation drives (key, microphone, paste). `Feedback` is who listens. The window is the only listener today; the bar, history and timing will be more listeners rather than more methods on `Platform`.
- **`core` owns its types.** `Transcript` and `Event` belong to `core`, and transcribe.cpp's own types stay inside `recognizer.rs`, so the rest of the program never depends on the speech library. Audio→audio stages will sit between the microphone and `Dictation::feed`, and text→text stages between `Dictation::finish` and the paste; each arrives with its first real use.
- **Events are generated for TypeScript.** `Event` and `Transcript` in `core`, and the shell's `Numbered` and `Snapshot`, derive serde and ts-rs. `moon run speechify:bindings` writes `packages/ui/src/bindings`, and CI fails if the committed files differ or new ones appear, so the window can't drift from Rust. Typed commands (tauri-specta) can replace this once the window has more than one command.
- **The model is downloaded by `core`.** `ModelFile::ensure` hashes the file it finds (about two seconds) and downloads again if the hash is wrong. A download hashes while it writes to a per-process temporary file, times out if the server stalls, and is renamed into place only once the hash matches. The app keeps models in its data directory; the tests keep them in `.build/models`. Both use the same code and the same `model.json`.
- **Dictation runs on its own thread.** Tauri owns the main thread for the window and tray. `core::start` blocks on a plain thread and talks to the window only through `Feedback`, which emits Tauri events.
- **The window is replaceable.** It can close and reopen at any time. The shell numbers every event and remembers the last status (downloading, loading, ready, or a failure while starting), the dictation in progress, the last finished one and a failure since then (such as a failed paste), under one lock. A window that opens asks for that snapshot and its number, holds live events until it arrives, then applies only newer ones, so a live event is never lost or undone by the catch-up. A failure after start is shown without stopping the app.
- **The window may only listen.** Its capability grants listening and unlistening to events, the app's own `replay` command, and reading the app version, nothing else. Closing the main window hides it, and on macOS clicking the Dock icon shows it again.
- **Releases come from CI only.** `.github/workflows/release.yml` builds a `.deb`, a signed macOS disk image and a Windows installer on every pull request, and publishes them as a nightly prerelease from `main` or a stable release from `release/X.Y`. The version is written once, in `Cargo.toml`. [releases.md](releases.md) covers channels, signing and why Alchemy isn't used.
- **React and Vite, no framework on top.** The window is a reducer over events. Vite builds it into `packages/ui/dist`, which Tauri embeds. TypeScript is linted with oxlint and formatted with dprint.
- **Errors are boxed and `Send + Sync`.** One error type is enough until a caller needs to react differently to different failures. Every failure (microphone, keys, clipboard, download) reaches `Feedback` as `Event::Failed`.
- **Rust 2024 edition, with workspace lints.** Clippy's warnings are errors in CI, and the extra lints are set once in the root `Cargo.toml` so editors see the same rules.
- **transcribe.cpp through its official `transcribe-cpp` crate.** It builds the C++ library from source, so there are no prebuilt binaries to fetch or track. The price is CMake and a C++ compiler at build time. On macOS, `core`'s build script links clang's runtime library, because ggml's Metal code checks the OS version at runtime and rustc doesn't link that library on its own.
- **Parakeet Unified 0.6B (Q8_0)** is the reference model: English, punctuated, and it streams with about two seconds of lookahead.
- **One CPU floor for every build.** Outside macOS, ggml tunes itself to the processor of the machine that builds it, so a build from a CI runner, or from a restored build cache, can crash with an illegal instruction on another processor; and simply turning that off leaves ggml with no vector instructions at all when Cargo drives CMake, which makes recognition far slower. `.cargo/config.toml` therefore pins x86-64-v3 (AVX2, FMA, F16C, BMI2, no AVX-512): Intel and AMD processors from about 2013 on. The flags do nothing on Apple silicon or other ARM processors. The crate's `dynamic-backends` feature, which picks the CPU code at runtime, is the step after this for speed and older processors.
- **Events, not polling.** Nothing asks whether the key is down. `os` has one thread that blocks until the system reports a key event, stamps it with the time and sends it on a channel; the microphone's callback does the same with audio. The only waits are for something to arrive. A press is judged by the times on its events, so it doesn't matter how busy the program is when they are read, and even the quickest tap is seen. Threads and channels are enough for this, so there is no async runtime.
- **Listening and writing down are separate threads.** `listen` (`listen.rs`) only waits for keys, so the microphone opens as soon as the key goes down, even while the model is still finishing the last dictation. Each press has its own channel of audio, which waits its turn; one thread writes the presses down, so pastes keep the order they were spoken in. A paste doesn't start while the key is down, because Right Shift would turn Ctrl+V into Ctrl+Shift+V: a text that is ready then is pasted when the key comes up.
- **Recording stops at the moment of release, not before it.** When the key comes up, the last tenth of a second of sound is still on its way through the sound system. The microphone stays open until a piece of audio captured after the release arrives (`Tail`), at most 300 ms, so the last word isn't cut. This happens on a short-lived thread, so the next press can open the microphone meanwhile.
- **Key events come from XInput2 on Linux and `handy-keys` elsewhere.** On X11, raw XInput2 events reach the app whatever window has the focus, include a lone Right Shift and cost nothing while no key is pressed; `x11rb` gives them without `unsafe`. On Windows (a low-level keyboard hook) and macOS (an event tap), `handy-keys` handles what is easy to get wrong, such as hooks lost over sleep and taps the system switches off. If macOS hides a release (while the Accessibility permission is off, say), the next ordinary keystroke shows that the key is up and ends the recording. If the listener itself ends, what was said is finished but not pasted, because nobody knows whether the key is still down. Its Windows hook thread wakes every 10 ms to see whether it should stop; it doesn't look at the keys then. It isn't used on Linux, where it reads `/dev/input` and needs extra permissions. Without the macOS Accessibility permission, the app stops at the start and says where to allow it.
- **Microphone at 16 kHz when the device offers it**, otherwise linear resampling without an anti-aliasing filter, which is good enough for speech recognition for now.
- **moon over the Cargo and npm workspaces.** Rust projects inherit `lint` (rustfmt and clippy) from `.moon/tasks/rust.yml`; TypeScript projects inherit `lint` (oxlint), `format` (dprint) and `typecheck` from `.moon/tasks/typescript.yml`. Debug builds and clippy load the window from Vite's dev server, so only `tauri build` needs the built window, and Tauri runs that build itself. `e2e:test`, `e2e:keyboard` and `ui-e2e:test` are the only tests. `lint` and `build` are not cached by moon, because moon's hash only covers a project's own files and Cargo already rebuilds incrementally. Rust crates live in `crates/` and JavaScript packages in `packages/`.
- **Test clips** are eight Svarah recordings (Indian English, CC BY 4.0). The test passes if every clip shows live text before release and the pasted text averages at most 15% word error rate against the human transcripts. A second test checks that the quickest tap is cancelled and pastes nothing, and a third presses the key again while the first dictation is still being finished: the second recording starts before the first paste, and both texts arrive in order. `e2e:keyboard` taps the real Right Shift 50 times and expects every press and release in order; CI runs it on Linux (under Xvfb), Windows and macOS.

## Known gaps

- Wayland: global keys and pasting into other apps don't work. The app starts, but only sees the key while an X11 (XWayland) window has the focus. The desktop portal for global shortcuts may not accept a lone Right Shift.
- On macOS, pasting runs on the dictation thread. Pasting presses the physical V key there, so it doesn't look up the keyboard layout, which macOS only allows on the main thread. This still needs checking on a Mac.
- The microphone opens when the key goes down, so the first few milliseconds can be lost.
- Only text is restored to the clipboard after pasting.
- Windows installers are not signed, and macOS builds are signed with a self-signed certificate rather than notarized.
- There is no in-app updater yet; installing a newer version over the old one keeps the downloaded model.
