# Design: the Rust version

This document describes how Speechify is put together and why. Every feature pull request updates it, so it always describes the current code.

## What exists

Speechify is a desktop app with a tray icon, a small status window, and a bar that floats near the bottom of the screen while you dictate. On first start it downloads the speech model and checks its hash. Then you hold Right Shift and speak: the microphone feeds a streaming speech model while the key is held, the bar and the window show the words as they are recognised, and when you let go the final text is cleaned up by a few rules and pasted into the app you are in. Presses shorter than 300 ms are cancelled. Closing the window hides it; the tray menu shows it again or quits. The window has three pages: Status, History (every finished dictation, with six totals) and Settings (switch the cleanup rules or the bar off).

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
| `core` (`crates/core`) | The product. `start` downloads the reference model if needed (`ModelFile`), loads it, and runs dictation forever. `Recognizer` loads a streaming model; a `Dictation` takes audio as it arrives and gives back a `Transcript`, then the final text. `dictate` runs one key press from start to paste. `Platform` and `Recording` are the traits `core` needs from the computer, and `Feedback` is where it reports each `Event`. |
| `core`'s `Library` | The user's data folder: `settings.json` and `history.jsonl` (one line per finished dictation). It is cheap to clone and shared between the shell's commands and the dictation thread. `Remembering` wraps any `Feedback` and records each finished dictation, so history is one more listener rather than a change to dictation. |
| `os` (`crates/os`) | The desktop's side. `Desktop` implements `Platform` with `Keys` (is Right Shift down), `Microphone` (default input, mixed to mono, resampled to 16 kHz) and `Paster` (clipboard plus Ctrl+V or Cmd+V, then the old text back if nothing else was copied meanwhile). |
| `speechify` (`apps/speechify`) | The Tauri shell: the window, the tray, single-instance, and one thread that runs `core::start`. Its `Feedback` forwards every event to the window and remembers the latest status and dictation for a window that opens later. |
| `ui` (`packages/ui`) | The window and the bar, in React: two pages of one Vite build. Both use `useStatus`, which replays what happened before the page opened, then follows events through one reducer. |
| `e2e` (`tests/e2e`) | Implements `Platform` and `Feedback` with recorded clips: the "key" stays down until the clip has been played into the microphone, pastes are collected, and live updates are counted. |
| `ui-e2e` (`tests/ui`) | Playwright against the window. Tauri's own `mockIPC` is bundled once and injected before the page loads; the test drives it with numbered events. |

`core` uses no other project. `os` uses only `core`. Nothing uses the app.

## Decisions

- **Interfaces split by job.** `Platform` is what dictation drives (key, microphone, paste). `Feedback` is who listens. The window is the only listener today; the bar, history and timing will be more listeners rather than more methods on `Platform`.
- **`core` owns its types.** `Transcript` and `Event` belong to `core`, and transcribe.cpp's own types stay inside `recognizer.rs`, so the rest of the program never depends on the speech library. Audio→audio stages will sit between the microphone and `Dictation::feed`, and text→text stages between `Dictation::finish` and the paste; each arrives with its first real use.
- **Text→text stages are a `TextStage` trait in a `TextPipeline`.** The pipeline runs on the final text, between `Dictation::finish` and the paste, so the bar keeps showing exactly what was heard. Stages are boxed trait objects in a `Vec`, as `tracing-subscriber` layers are, so settings can build a different list at runtime without generics leaking into `dictate`. The first stages are rules (`crates/core/src/cleanup`), applied line by line on whole words so line breaks survive. They are deliberately conservative: only unambiguous fillers ("um", "uh", "erm", "hmm") go, so "ER", "mm" and "Ah," stay; a filler's full stop replaces a comma before it, and when a filler opened a sentence the next word takes its capital; a repeated plain word collapses into its first copy ("I I", "the the", keeping its quote and capital) unless it is often meant twice ("had had", "very very", "is is"), while numbers and tokens like "C++" never collapse; punctuation that stands alone is attached to the word before it, and a line's first word is capitalised only if it is a plain lowercase word, so "iPhone", paths and links keep their shape. Lists, numbers and corrections are left to the language-model stage, where rules would guess wrong.
- **Events are generated for TypeScript.** `Event` and `Transcript` in `core`, and the shell's `Numbered` and `Snapshot`, derive serde and ts-rs. `moon run speechify:bindings` writes `packages/ui/src/bindings`, and CI fails if the committed files differ or new ones appear, so the window can't drift from Rust. Typed commands (tauri-specta) can replace this once the window has more than one command.
- **The model is downloaded by `core`.** `ModelFile::ensure` hashes the file it finds (about two seconds) and downloads again if the hash is wrong. A download hashes while it writes to a per-process temporary file, times out if the server stalls, and is renamed into place only once the hash matches. The app keeps models in its data directory; the tests keep them in `.build/models`. Both use the same code and the same `model.json`.
- **Dictation runs on its own thread.** Tauri owns the main thread for the window and tray. `core::start` blocks on a plain thread and talks to the window only through `Feedback`, which emits Tauri events.
- **The window is replaceable.** It can close and reopen at any time. The shell numbers every event and remembers the last status (downloading, loading, ready, or a failure while starting), the dictation in progress, the last finished one and a failure since then (such as a failed paste), under one lock. A window that opens asks for that snapshot and its number, holds live events until it arrives, then applies only newer ones, so a live event is never lost or undone by the catch-up. A failure after start is shown without stopping the app.
- **The window may only listen.** Its capability grants listening and unlistening to events, the app's own `replay` command, and reading the app version, nothing else. Closing the main window hides it, and on macOS clicking the Dock icon shows it again.
- **Releases come from CI only.** `.github/workflows/release.yml` builds a `.deb`, a signed macOS disk image and a Windows installer on every pull request, and publishes them as a nightly prerelease from `main` or a stable release from `release/X.Y`. The version is written once, in `Cargo.toml`. [releases.md](releases.md) covers channels, signing and why Alchemy isn't used.
- **Settings are read at each press.** `run` asks the `Library` for the current settings every time the key goes down and builds the text pipeline from them, so a change in the window applies from the next dictation without restarting anything; the shell's bar checks its switch the same way. Settings are written whole to a temporary file and renamed into place.
- **History is a file of JSON lines.** Appending one line per dictation is all the writing it needs. A line cut short by a crash loses only itself: the next append starts on a new line, and lines are parsed one by one from the end, so a bad line or invalid byte is skipped. Reading takes the newest 200 and runs off the window's thread; the totals say they cover those 200. Settings that can't be read are kept as `settings.damaged.json` and the defaults are used; writes hold the settings lock from the temporary file to the rename. A database can replace these files when search or editing arrives.
- **Even rows.** The six totals on the History page sit in a CSS grid whose column count follows the width of its container: six, then three, then two. Each count divides six, so the tiles never break into a row of five and a row of one. Playwright checks the rows at three widths.
- **The bar is a second window that the shell moves.** It is transparent, undecorated, always on top, out of the taskbar, can't take focus and lets clicks through, so it never takes the cursor or keyboard from the app you are dictating into. The bar is shown exactly while the shell remembers a dictation in progress: when that changes under the shell's lock, the event is sent first and then one show or hide is queued on the main thread (`bar.rs`), so the dictation thread never waits on the window and the bar can't disagree with a window's catch-up. It appears at the bottom centre of the screen under the cursor, placed in that screen's own pixels, so mixed-DPI setups work. On X11 it is told not to take focus when mapped. The page only draws the end of the live text, anchored to the right so the newest words are always visible.
- **React and Vite, no framework on top.** The window is a reducer over events. Vite builds it into `packages/ui/dist`, which Tauri embeds. TypeScript is linted with oxlint and formatted with dprint.
- **Errors are boxed and `Send + Sync`.** One error type is enough until a caller needs to react differently to different failures. Every failure (microphone, keys, clipboard, download) reaches `Feedback` as `Event::Failed`.
- **Rust 2024 edition, with workspace lints.** Clippy's warnings are errors in CI, and the extra lints are set once in the root `Cargo.toml` so editors see the same rules.
- **transcribe.cpp through its official `transcribe-cpp` crate.** It builds the C++ library from source, so there are no prebuilt binaries to fetch or track. The price is CMake and a C++ compiler at build time. On macOS, `core`'s build script links clang's runtime library, because ggml's Metal code checks the OS version at runtime and rustc doesn't link that library on its own.
- **Parakeet Unified 0.6B (Q8_0)** is the reference model: English, punctuated, and it streams with about two seconds of lookahead.
- **One CPU floor for every build.** Outside macOS, ggml tunes itself to the processor of the machine that builds it, so a build from a CI runner, or from a restored build cache, can crash with an illegal instruction on another processor; and simply turning that off leaves ggml with no vector instructions at all when Cargo drives CMake, which makes recognition far slower. `.cargo/config.toml` therefore pins x86-64-v3 (AVX2, FMA, F16C, BMI2, no AVX-512): Intel and AMD processors from about 2013 on. The flags do nothing on Apple silicon or other ARM processors. The crate's `dynamic-backends` feature, which picks the CPU code at runtime, is the step after this for speed and older processors.
- **A polling loop, not async.** `core` checks the key every 15 ms and feeds the model whenever 100 ms of audio has built up.
- **Microphone at 16 kHz when the device offers it**, otherwise linear resampling without an anti-aliasing filter, which is good enough for speech recognition for now.
- **moon over the Cargo and npm workspaces.** Rust projects inherit `lint` (rustfmt and clippy) from `.moon/tasks/rust.yml`; TypeScript projects inherit `lint` (oxlint), `format` (dprint) and `typecheck` from `.moon/tasks/typescript.yml`. Debug builds and clippy load the window from Vite's dev server, so only `tauri build` needs the built window, and Tauri runs that build itself. `e2e:test` and `ui-e2e:test` are the only tests. `lint` and `build` are not cached by moon, because moon's hash only covers a project's own files and Cargo already rebuilds incrementally. Rust crates live in `crates/` and JavaScript packages in `packages/`.
- **Test clips** are eight Svarah recordings (Indian English, CC BY 4.0). The test passes if every clip shows live text before release and the pasted text averages at most 15% word error rate against the human transcripts. A second test checks that a short tap is cancelled and pastes nothing. A third set runs the old app's filler and repetition scenarios through `TextPipeline::rules()`, and a fourth checks that finished dictations are kept newest first and that settings persist and switch cleanup off.

## Known gaps

- Wayland: global keys and pasting into other apps don't work.
- On macOS, keys and pasting run on the dictation thread. Pasting presses the physical V key there, so it doesn't look up the keyboard layout, which macOS only allows on the main thread. This still needs checking on a Mac.
- The microphone opens when the key goes down, so the first few milliseconds can be lost.
- Only text is restored to the clipboard after pasting.
- On macOS, showing the bar may still bring Speechify to the front; a non-activating panel (as Handy uses) would fix that. On Wayland the bar's position is up to the compositor.
- Windows installers are not signed, and macOS builds are signed with a self-signed certificate rather than notarized.
- There is no in-app updater yet; installing a newer version over the old one keeps the downloaded model.
