# Speechify

Speechify is an open-source voice-dictation app that runs entirely on your computer. Hold a global shortcut, speak, and cleaned-up text is typed into whichever app has focus. It is inspired by Wispr Flow, written from scratch, and tuned for Indian English by default.

## Status and known gaps

This is a first draft. It has passed its automated tests on Linux. On macOS a person installed a release candidate (17 November 2026), dictated into another app with the physical shortcut, downloaded the diagnostics file and quit cleanly. Nobody has run it on Windows yet. Expect rough edges.

Known gaps:

- **Wayland.** The app cannot watch global shortcuts or type into other apps there. Click the bar, or bind `speechify --toggle` to a system shortcut. The text is put on the clipboard and shown on a copy card.
- **No field watching.** The app does not watch a text field after pasting. It learns from corrections when you edit a dictation in History, and from the nightly review.
- **Language model is separate.** The optional cleanup model needs Ollama (or another server) installed on its own. The app can ask Ollama to download a model, but it cannot install Ollama.
- **Command Mode needs the language model.** Without it, a command shows an error.
- **Clipboard restore covers text only.** If you had an image or files on the clipboard, they are not put back after a paste.
- **Mac Fn key.** It cannot be used as a shortcut. The default on every system is Right Shift.
- **Unsigned installers.** Windows will warn about an unknown publisher. The macOS app is signed with Speechify's own certificate, not an Apple Developer ID, so the first time you open it macOS asks you to allow it under System Settings › Privacy & Security › Open Anyway. Updates after that keep the Accessibility permission.
- **Not built yet:** retrying a dictation from History, dragging or docking the bar, a scratchpad shortcut, mouse-button shortcuts, IDE file tagging, and detecting playing media before muting. The mute option mutes all system output while you dictate.

## What it does

**Dictation**
- Push-to-talk on Right Shift, hands-free by double-tapping it (or with a shortcut), and a click on the bar.
- Dictations up to 20 minutes, with a warning at 19.
- Paste last, copy last, and cancel with Undo.
- Optional sounds, optional muting of system audio, pick your microphone.

**Cleanup**
- Rule-based formatter that always runs: fillers, self-corrections, spoken punctuation and line breaks, numbers, lists, spelling, tone.
- Optional local language model (Ollama or any OpenAI-compatible server) for natural rewriting. Its answer is checked, and the rule-based text is used if the answer looks wrong or late.
- Indian English by default: colour/organise spelling, lakh and crore grouping, the rupee sign. All of it is switchable.
- Tone per destination: casual in WhatsApp, formal in email, literal in terminals and code editors.
- Dictionary, snippets, and "press enter" to send.
- Command Mode: select text, speak an instruction, and the selection is replaced.

**Learning**
- Edits you make in History become dictionary entries and worked examples.
- A nightly teacher (a larger speech model and a larger language model) re-checks the day's recordings.
- Reviewed dictations can be exported as JSON Lines for fine-tuning elsewhere. Nothing is fine-tuned on your machine.

**Insights and history**
- Searchable history with playback, editing, flagging and deletion.
- Words, speed, streaks, an activity calendar, per-app and per-category breakdowns, latency, and accuracy against the teacher.
- Notes page, retention settings, and a Models page for downloads.

## Using it

Default shortcuts. To change one, click Record next to it in Settings and press the new keys.

| Action | Windows and Linux | macOS |
| --- | --- | --- |
| Push to talk (hold) | Right Shift | Right Shift |
| Hands-free | Double-tap Right Shift | Double-tap Right Shift |
| Command Mode | Ctrl+Meta+Alt | Ctrl+Alt+Meta |
| Paste last dictation | Alt+Shift+Z | Ctrl+Meta+V |
| Copy last dictation | Alt+Shift+X | Ctrl+Meta+C |
| Cancel | Esc | Esc |

Meta is the Windows key on Windows, Super on Linux and Command on a Mac. A shortcut can name one side of a modifier (Right Shift, Left Ctrl, Right Alt, Left Meta); plain Shift, Ctrl, Alt or Meta means either side. Upgrading keeps the shortcuts you already have. Any shortcut can also be a double-tap: tap the keys twice quickly while recording it, and Settings shows it as "Right Shift twice" (stored as `Right Shift x2`). It goes off on the second press, which must start within half a second of letting go of the first.

- **Hold** the push-to-talk shortcut, speak, let go. A press shorter than half a second is a tap and records nothing.
- **Double-tap** push-to-talk, or press the hands-free shortcut, to keep recording without holding. Press any dictation shortcut again (or the stop button on the bar) to finish. A second press within half a second of that stop only completes a double-tap; it does not start a new recording.
- **Hold push-to-talk, then add the hands-free shortcut's extra key** (for example Ctrl+Meta, then Space, with Ctrl+Meta+Space as hands-free) to switch without letting go.
- **Shortcuts made only of modifiers** (Right Shift, Ctrl+Meta) open the microphone once held alone for 150 ms, or on a clean tap. The chime and the bar wait until half a second after the press. If another key joins before then, as in Shift+A or Ctrl+Meta+D, it was typing or another app's shortcut: the recording is dropped without a sound.
- **Esc** throws the recording away. The bar offers Undo, which transcribes it after all.
- **Command Mode:** select text, hold the command shortcut, say what to do ("make this shorter"), let go.
- `speechify --toggle` starts or stops dictation in the running app. `speechify --cancel` cancels.

### The bar

A small pill sits at the bottom centre of the screen. At rest it is a thin handle that reads "Click to dictate" only while the pointer is on it; clicks anywhere else, even right next to it, go to the app underneath (on Wayland, which does not tell apps where the pointer is, the whole bar area takes clicks). While you speak it shows a waveform, a cancel button and, in hands-free mode, a stop button. Command Mode adds a "Command" label. While working it shimmers, and on success it shows a check and the word count.

If no text field has focus, or the paste fails, the bar shows a **copy card** above the pill. The card holds the text with a Copy button, so nothing you said is lost. Short notices ("No speech heard", "Dictation cancelled") appear in the same place.

## First-run setup

1. Open the Models page and download Parakeet Unified 0.6B (about 0.7 GB), which recognises speech as you talk. It needs a graphics card to keep up. Whisper large-v3 (about 1.7 GB) is optional: it reviews the day's dictations overnight.
2. Optional: install [Ollama](https://ollama.com), then on the Models page pull the cleanup model (`qwen3:1.7b` by default). Without it, the rule-based formatter does the cleanup.
3. Optional: pull a larger model for the nightly teacher (`qwen3.5:9b-q4_K_M` by default) and download Whisper large-v3 for it.
4. On macOS, allow the microphone when asked. Accessibility access is needed to type into other apps. You allow it once: Speechify updates itself from Settings or the menu bar, and updates keep the permission.
5. Hold the shortcut and talk.

## How it works

```
 shortcut        microphone        speech model         cleanup            paste
 ─────────▶ record ─────▶ trim ─────▶ (on device) ─────▶ rules, or ─────▶ clipboard + Ctrl/Cmd+V
 (key state)   16 kHz    silence      Whisper/Parakeet    language model    then restore clipboard
                                                          + rules
                                                               │
                         SQLite + WAV on disk ◀────────────────┘
                                   │
                          nightly teacher ──▶ dictionary, examples, export
```

How it is built is in [docs/architecture.md](docs/architecture.md).

## Privacy

Everything stays on the machine unless you point Speechify at a server on another computer: one SQLite database plus WAV recordings in the app data folder. There is no telemetry and there are no accounts. The app only uses the network to download speech models from Hugging Face, to ask Ollama to pull a model, to reach servers you set up yourself, and, on macOS only, to check GitHub for updates (a minute after start, then every six hours, and when you ask) and download one from GitHub when you install it. Ollama on this machine keeps everything local. A remote speech server receives the recording of each dictation. For cleanup, a remote language-model server receives the words you dictated, the name and window title of the app you are typing into, your dictionary terms and worked examples, and, when a long dictation is cleaned in blocks, up to 400 characters of the text already cleaned up (which can include expanded snippets). For Command Mode, it receives the selected text, the spoken instruction and your dictionary terms. Each dictation in the history also keeps its cleanup steps, with the text before and after each step that changed it; they are deleted with the dictation. In Settings you can keep history forever, for a day, or not at all, and choose whether recordings are kept. The diagnostics log in the app's log folder records only fixed stage names and outcomes. Settings › Download diagnostics saves a support file to Downloads with that log and, on macOS, Speechify's crash stacks without their private fields; neither ever holds dictated text, audio or clipboard contents.

## Building

| Tool | Version |
| --- | --- |
| Rust | 1.99.0, pinned in `rust-toolchain.toml` (rustup installs it with rustfmt, clippy and llvm-tools) |
| Node | 24 (CI uses 24.21.0) |
| Python 3 | any recent 3, standard library only |

Linux also needs the WebKitGTK, GTK and ALSA development packages (Ubuntu 24.04):

```
sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  libasound2-dev libx11-dev libxtst-dev libxi-dev
```

Windows needs the MSVC build tools and WebView2, macOS the Xcode command line tools.

```
python3 scripts/fetch-native.py      # speech runtime into desktop/resources/native (use `python` on Windows)
npm ci                               # Node dependencies and Playwright Chromium
npm run tauri -- dev                 # Vite dev server plus the app
```

`fetch-native.py` downloads the pinned transcribe.cpp wheel, checks its SHA-256 and unpacks only the native libraries; rerunning it is a no-op. A debug build of the desktop app loads the runtime from `SPEECHIFY_NATIVE_DIR` when it is set; release builds, including installed ones, always use the bundled runtime. The app downloads speech models itself. All [Cargo manifests](docs/architecture.md#cargo-manifests) are checked in, so Cargo can read the workspace immediately after checkout.

Without root on Linux, unpack the packages into `.build/sysroot` instead:

```
python3 scripts/bootstrap-linux.py
source scripts/local-env.sh          # PKG_CONFIG_PATH, LIBRARY_PATH, RUSTFLAGS; CARGO_BUILD_JOBS=3 unless set
npm ci
cargo build -p speechify
```

Checks CI runs:

```
npm run build                        # tsc, then vite build into packages/ui/dist/
cargo build -p speechify --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
npm run format:check                 # `npm run format` rewrites
```

### Installers

```
python3 scripts/fetch-native.py
npm ci
export SPEECHIFY_VERSION=0.1.0
npm run tauri -- build --ci --config "{\"version\":\"$SPEECHIFY_VERSION\"}" --bundles deb -- --locked    # Linux
npm run tauri -- build --ci --config "{\"version\":\"$SPEECHIFY_VERSION\"}" --bundles app -- --locked    # macOS
npm run tauri -- build --ci --config "{\"version\":\"$SPEECHIFY_VERSION\"}" --bundles nsis -- --locked   # Windows
```

Output lands in `target/release/bundle/`. On macOS, `scripts/macos-package.sh` signs the `.app`, wraps it in a `.dmg` and writes the update archive. Without the signing secrets it signs ad hoc, which loses Accessibility access on every reinstall.

## Testing

```
bash scripts/fetch-test-fixtures.sh   # runtime + three small test models; on Windows (Git Bash) add `python`
source .build/test-env.sh
cargo test --workspace --locked
npm test                              # interface (Vitest, jsdom)
npx moon run :lint :test :build --affected --downstream deep   # what your uncommitted changes reach
```

`fetch-test-fixtures.sh` writes `.build/test-env.sh`, which sets `SPEECHIFY_NATIVE_DIR`, `SPEECHIFY_TEST_MODEL`, `SPEECHIFY_TEST_TOKEN_MODEL` and `SPEECHIFY_TEST_STREAM_MODEL`. Without them the speech-engine tests skip, unless `SPEECHIFY_REQUIRE_NATIVE=1` (set by CI and `core:coverage`) makes them fail.

Narrower runs:

```
cargo test -p speechify-core format
cargo test -p speechify-application session
npx vitest run --root packages/ui tests/format.test.ts
```

The `os` and `desktop` tests are Linux-only and start their own X server, sound server and session bus. They need `Xvfb`, `pulseaudio`, `pulseaudio-utils`, `libasound2-plugins` and `dbus-daemon`, plus the test fixtures. On a machine with a live desktop session, use these tests rather than launching the app, which takes keys and pastes into whatever is focused.

### Coverage

```
npx moon run core:coverage application:coverage os:coverage desktop:coverage ui:coverage
```

| Project | Requirement |
| --- | --- |
| `core` | 85% of lines (`--fail-under-lines=85` in `packages/core/moon.yml`) |
| `application` | 85% of lines (`--fail-under-lines=85` in `packages/application/moon.yml`) |
| `os` | 85% of lines, not counting `packages/os/src/capture/device.rs` (`--fail-under-lines=85` in `packages/os/moon.yml`) |
| `desktop` | At most 52 uncovered lines (`--fail-uncovered-lines` in `desktop/moon.yml`) |
| `ui` | 85% of lines, functions, branches and statements (`packages/ui/vitest.config.ts`) |

Reports go to `coverage/<project>/`. Rust coverage needs `cargo install cargo-llvm-cov --version 0.9.1 --locked`.

### End-to-end tests

The interface runs in Chromium against a seeded SQLite library per test (`tests/e2e/fixtures/library.json`), with no desktop window, speech runtime or models. `npm ci` installs Chromium; on Linux, `npx playwright install-deps chromium` adds its system libraries.

```
npm run e2e:ui                                  # Playwright UI Mode: pick cases, inspect traces
npm run e2e                                     # headless
npm run e2e -- --grep Learning                  # one feature
npm run e2e -- --project=slow --headed          # watch it, with a pause after each action
npx playwright show-report .build/e2e/report
```

Browser coverage (CI requires 95% and every changed line in `packages/ui/src/`):

```
npx nyc --nycrc-path tests/e2e/nyc.config.json --silent -- true
SPEECHIFY_E2E_COVERAGE=1 npm run e2e
npx nyc report --nycrc-path tests/e2e/nyc.config.json
npx nyc check-coverage --nycrc-path tests/e2e/nyc.config.json --statements 95 --branches 95 --functions 95 --lines 95
```

### Performance gate

`perf` measures transcription, cleanup and the scenarios in `tools/performance/perf/scenarios.json` with the default models in `packages/core/defaults.json`. On a pull request CI runs it when the change reaches `perf:measure`, compares the branch with the pull request's base branch (`main`, or the branch below it in a stack) on the same runner, and posts the result as a comment. A regression is reported in the comment and does not fail the pull request, but a measuring or reporting job that itself fails does. To run it locally (Linux or macOS, port 8089 free):

```
npx moon run perf:measure    # writes .build/perf/local/head/<round>.json for PERF_ROUNDS rounds (default 5)
python3 tools/performance/perf/perf_report.py .build/perf/local --head-sha local --out-json .build/perf/record.json --out-md .build/perf/comment.md
npx moon run perf:test perf:test-report
```

Set `PERF_MAIN_BIN` to another `perf` binary and add `--main-sha <commit>` to compare with it: its rounds go to `main/`, and a difference beyond the noise margin is measured for as many rounds again in `confirm/`. `PERF_LLM_PORT` picks another port.

### CI

`.github/workflows/ci.yml` runs on pull requests and, through `release.yml`, on pushes. On a pull request moon picks the affected tasks; pushes run all of them. `Test (ubuntu-24.04)`, `Test (windows-2025)` and `Tauri full coverage gate` are required checks. A pull request must contain the latest commit of its base branch, so rebase when CI says "This branch is behind main".

GitHub sometimes runs out of macOS runners, and a job then fails with "The job was not acquired by Runner of type hosted even after multiple attempts" before any step runs. `.github/workflows/retry-unstarted.yml` watches `CI` and `Release`: when a first attempt fails and every failed job never got a runner, it retries the failed jobs once. A job that ran and failed is never retried, except `Tauri full coverage gate` when its only failed step is the check that every platform passed, since that step fails whenever a macOS job missed its runner. A newer push to a pull request cancels its older CI and release runs, which frees their runners.

## Releasing

`.github/workflows/release.yml` publishes a nightly prerelease (`<version>-nightly.<run>`) on every push to `main`, and a stable release (the exact version) on every push to the current `release/X.Y` branch. The version lives only in `[workspace.package]` in the root `Cargo.toml`. A commit message containing `[no-release]` skips publishing, and an existing tag is never replaced.

Cutting a stable release (needs the repository admin role):

1. Set the new version in the root `Cargo.toml`, run `cargo update --workspace`, and merge to `main`.
2. Run `scripts/cut-release.sh 0.2`. It retires the current line and creates `release/0.2`, which publishes `v0.2.0`.
3. Set `main` to the next minor version.

Patch releases: land the fix on `main`, then open a pull request into the current release branch that cherry-picks it and bumps the patch version with its `Cargo.lock`. Merge one at a time. Older release branches take no changes.

Pushes fail without these secrets: `MACOS_CERTIFICATE_P12` (base64 `.p12`) and `MACOS_CERTIFICATE_PASSWORD`, which sign the macOS app; and `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, which sign updates. Never replace the certificate: users would have to allow Accessibility again. `dependabot-security.yml` needs `DEPENDABOT_ALERTS_TOKEN` to auto-merge security fixes.

## Licence

MIT. See [LICENSE](LICENSE).
