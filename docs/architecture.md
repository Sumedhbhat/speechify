# Architecture

Speechify is a moon workspace. Each directory below is one moon project, and each Rust one is also a crate in the Cargo workspace.

```
speechify/
  desktop/                    desktop      speechify              the Tauri process: windows, tray, threads, commands, service wiring; the binary
  packages/
    core/                     core         speechify-core         the engine: recognition, cleanup, formatting, storage, learning
    application/              application  speechify-application  dictation, review, history, vocabulary, settings and models: what the app does for its user
    os/                       os           speechify-os           microphone, key state, clipboard, focused window
    ui/                       ui           (TypeScript)           main window and floating bar, built with Vite
  tools/
    performance/
      perf/                   perf         speechify-perf         the performance gate: speed of the default models and the cleanup scenarios
      bench/                  bench        speechify-bench        offline evaluation of the engine on recorded clips
    ci/                       same-build.py (compares two perf builds)
    lint/                     ast-grep rules and their tests (sgconfig.yml at the root points here)
  tests/
    e2e/                      e2e          speechify-e2e          Playwright tests of the interface against isolated, seeded libraries
  scripts/                    fetch-native.py, Linux bootstrap helpers
  .moon/                      workspace.yml (the project list and its constraints), tasks/all.yml (shared file groups), toolchains.yml (Rust dependency inference)
```

`desktop/` is the one executable. The libraries it is built from are under `packages/`, and the offline quality tools under `tools/performance/`. Dependencies go one way:

```
ui ──────────────┐
os ──────────────┼──▶ desktop
application ─────┤
core ──┬─────────┘   (startup and model wiring only)
       ├──▶ application
       ├──▶ perf
       └──▶ bench
```

## Layers

Each project has a moon `layer` and two tags. The `layer/*` tag is its role and sets what it may depend on; the `scope/*` tag only groups related projects and grants nothing.

| Project | moon layer | Role | Scope | May depend on |
| --- | --- | --- | --- | --- |
| `desktop` | `application` | `layer/host` | `scope/desktop` | `application`, `os`, `ui` (bundling), `core` (startup and model wiring only) |
| `ui` | `library` | `layer/presentation` | `scope/desktop` | nothing in the workspace |
| `application` | `library` | `layer/application` | `scope/product` | `core` |
| `os` | `library` | `layer/platform` | `scope/desktop` | nothing in the workspace |
| `core` | `library` | `layer/engine` | `scope/speech` | nothing in the workspace |
| `bench` | `tool` | `layer/benchmark` | `scope/quality` | `core` |
| `perf` | `tool` | `layer/performance` | `scope/quality` | `core` |
| `e2e` | `automation` | `layer/e2e` | `scope/desktop` | `application` and `core` (test backend), `ui` (served by Vite) |

`application` describes what it needs from the operating system through the `Platform` trait, and `desktop` supplies the concrete adapters.

Moon enforces the project graph in `.moon/workspace.yml` through `enforceLayerRelationships` and `tagRelationships`. Projects with the same role tag may depend on each other. `core` may also use a `layer/foundation` project; none exists. Moon's `project://^` input covers direct dependencies only, so such a project's files would have to be added to the inputs of `core`'s tasks and of `perf:release` and `perf:measure`.

Desktop’s direct engine access belongs in `desktop/src/wiring/`, and commands call `speechify-application`. The [interface layout](#the-interface) describes the direction of UI imports.

## Projects and their gates

Each project's tasks and their inputs are in its `moon.yml`. Inputs that several projects share, such as the Rust toolchain files or the CI setup, are file groups in `.moon/tasks/all.yml`. A task also depends on the files of the projects it uses, except their Markdown.

Moon's Rust plugin infers project dependencies from direct paths in each crate's `Cargo.toml`. Both `desktop` and `e2e` still list `ui` in `moon.yml` under `dependsOn`. Desktop embeds the built interface and Playwright loads it from Vite.

### Cargo manifests

Edit the tracked manifests directly. The root `Cargo.toml` lists the workspace members, defines the shared version, edition and license in `[workspace.package]`, and pins external libraries in `[workspace.dependencies]`. Each crate selects the libraries and features it needs.

- For an external dependency, use `serde.workspace = true` or `serde = { workspace = true, features = ["derive"] }`. To change a pin, edit the root and run `cargo update -p <crate> --precise <version>`. Commit the updated `Cargo.lock`.
- For another project, use a direct path such as `speechify-core = { path = "../core" }` in `application`. Moon's Rust plugin 1.0.12 misses paths inherited from the workspace, so those relationships would escape layer checks and affected-project detection.
- When `application` tests enable `core`'s `fakes` feature, only the extra `[dev-dependencies]` entry inherits the path. Both entries resolve to the same crate. Repeating the direct path in both tables makes this plugin classify the production dependency as development-only.

Cargo resolves dependencies and checks the lockfile during `--locked` builds. Moon applies the workspace's layer and tag rules when it builds the project graph, including during CI's affected-task query. Keeping external versions at the root is a repository convention. Cargo allows a member to declare its own version.

| Project | Targets | Runs when |
| --- | --- | --- |
| `core` | `lint`, `test`, `coverage` | `packages/core/` changes, or `Cargo.lock`, the toolchain, or the CI and moon setup |
| `application` | `lint`, `test`, `coverage` | `packages/application/` or `packages/core/` changes, or the shared Rust files above |
| `os` | `lint`, `test`, `coverage` | `packages/os/` changes, or the shared Rust files |
| `desktop` | `lint`, `test`, `build`, `coverage` | anything it is built from: `desktop/`, `application`, `core`, `os`, or the `ui` build |
| `ui` | `lint`, `test`, `build`, `coverage` | `packages/ui/`, `package.json` or `package-lock.json` changes |
| `perf` | `lint`, `test`, `test-report`, `release`, `measure` | `measure` runs when `tools/performance/perf/` or `packages/core/` changes, or the root `Cargo.toml`, the toolchain, the speech runtime pin, the report action, or the CI and moon setup. Not for `Cargo.lock` alone |
| `bench` | `lint`, `test` | `tools/performance/bench/` or `packages/core/` changes |
| `e2e` | `lint`, `test`, `run` | `run` drives the interface in Chromium and is affected by changes to `tests/e2e/`, `ui`, `application`, `core`, or the shared Rust and npm files. `lint` checks the specs and adapter. `test` runs the Rust fixture tests |

`measure` is the performance gate. It leaves `Cargo.lock` out of Moon's inputs. Changes to `packages/core/Cargo.toml` reach the gate through the direct dependency on `core`. The root `Cargo.toml` is also an input, so any edit to it, including a pin `perf` does not use, runs the gate. On a platform where the pull request's `perf` binary is the same as the base's, only the pull request's build is measured. A lockfile-only change still runs every Rust test.

The CI and moon setup means `.moon/`, `tools/ci/` and `.github/workflows/ci.yml`. A change there reaches every task. A change only to `docs/` or a top-level Markdown file reaches none.

To see what a change would run, and why (each task lists the files that reached it):

```
npx moon query affected --downstream deep                  # uncommitted changes
npx moon query affected origin/main:HEAD --downstream deep        # the branch since main
echo '{"files":["packages/core/src/llm/prompts.rs"]}' | npx moon query affected --downstream deep
npx moon query projects                                    # projects and their edges
```

## `core` and `application`

Neither crate touches a device. The controller asks for what it needs through traits in `packages/application/src/services/`, one file each, and the tests supply fakes. The fakes of the engine's recogniser and rewriter live in `core` behind the `fakes` feature, which only `application`'s tests turn on.

- **`Platform`** is the operating system: start and stop capture, report the focused app and whether it takes text, read the selection, paste, copy, press Enter, play a chime, mute audio, show the bar, save and load recordings, and tell the time. It is the union of small service traits, and anything that implements them all is a `Platform`: `Microphone` (`start_capture`, `stop_capture`, `recorded`), `FocusedApp` (`target`, `focus`, `selection`), `Paster` (`paste`, `press_enter`), `Clipboard` (`copy`), `Sounds` (`chime`, `mute`), `Overlay` (`show`, with the `Bar` states), `AudioFiles` (`save_audio`, `load_audio`, `delete_audio`) and `Time` (`clock`, `monotonic_ms`).
- **`Engines`** is the loaded models: the everyday recogniser and rewriter, the teacher's larger pair, and a `warm` hook.

`Controller<P: Platform, E: Engines>` owns the state machine and drives the pipeline. The state machine, `Session` in `dictation/session/`, is pure: an event and the time in, a list of effects out, with each state's transitions in its own file. The controller runs each effect through its handler in `dictation/controller/`, one file per effect, joined by one `match`. Its tests run whole dictations with a fake `Platform` and fake engines. The clock is also passed in (`Clock { now, offset_min }`), so nothing in `core` reads the time itself.

The commands the interface calls are use cases too. `Library` in `packages/application/src/library/` holds the interface's database connection and builds the worker's `Controller` on a connection of its own, choosing the first run's models. The operations behind the pages live beside it: history, editing and learning from a correction, deleting dictations with their recordings (`history/`), the nightly review's status and training export (`review/`), the model catalog, downloads and the language model server (`models/`), the Style page's preview (`preview/`), and saving settings, which checks the shortcuts, then sets the login item, then stores. Each Tauri command in `desktop/src/commands/`, one file per feature, translates its request into one of these calls and its result into the reply or event the interface expects.

`os` has no dependency on `core`. `desktop` joins them. `desktop/src/wiring/` is its composition root, the only place that may use `core` directly and the only place that picks concrete types: `startup.rs` opens the `Library` and has it build the `Controller`, handing it the device probe it uses to plan the first run's models; `mod.rs` holds `Desktop`, and one file per service trait (`microphone.rs`, `focused_app.rs`, `paster.rs`, `clipboard.rs`, `sounds.rs`, `overlay.rs`, `audio_files.rs`, `time.rs`) implements it for `Desktop` with the `os` adapters, converting capture to the engine's 16 kHz samples and saving recordings through `application`'s `storage::Recordings`; and `engines.rs` implements `Engines` with the real runtime and Ollama client, wrapped by `diagnosed.rs` so each recognition and rewrite writes its stage to the diagnostics log as it happens.

## Modules

`application`:

| Module | Role |
| --- | --- |
| `dictation/session/` | `Session`, the state machine: hold, tap, double-tap lock, cancel, limits. `mod.rs` has `Event`, `Effect`, `Notice` and the rules every state shares; `idle.rs`, `held.rs`, `tap_wait.rs`, `locked.rs` and `busy.rs` each hold one state's transitions |
| `dictation/controller/` | `Controller`: `mod.rs` turns events into effects and runs each through its handler, one file per effect (`start.rs`, `mode.rs`, `stop.rs`, `discard.rs`, `retry.rs`, `paste_last.rs`, `copy_last.rs`, `notice.rs`), with the work they share beside them: `listen.rs` (pieces while recording), `process.rs` (running the pipeline), `deliver.rs` (focus check, paste, copy card), `remember.rs` (history, recordings, retention), `feedback.rs` (the held-back chime, mute and bar) and `review.rs` (`review_if_due`) |
| `services/` | `Platform` and the service traits it joins, one file each, with `Focus` and the `Bar` states; `Engines` |
| `shortcuts/` | Parses shortcuts (`key.rs`, `chord.rs`, `shortcut.rs`, `bind.rs`), tracks chords over raw key state (`tracker.rs`) |
| `library/` | `Library`: the interface's database connection (`connection.rs`), settings and rules, the vocabulary (dictionary, suggestions, snippets) and notes |
| `history/` | History, edits and what they teach, deleting with recordings, statistics |
| `review/` | The nightly review's last run and report, its status and training export |
| `models/` | Speech model catalog and deletion (including files of models the catalog no longer lists), downloads, progress; the language model server's status and pulls |
| `storage/` | Recordings on disk: `recordings.rs` (save, load, play back and delete, finding a recording under its compressed name) and `compaction.rs` (compressing older WAV recordings to FLAC in the background, checking each one decodes to the same samples before the WAV is removed) |
| `preview/` | The Style page's formatting preview (private; an operation on `Library`) |
| `pointer/` | Which parts of the bar take clicks |
| `insights/` | Statistics from history |

`core`:

| Module | Role |
| --- | --- |
| `pipeline` | One dictation from audio to text. `run_live` is the entry point; `compose` turns words into typed text through the text stage |
| `pipeline/text` | The text stage: the `TextStep` trait, `TextContext`, the chain that folds the steps in priority order, and `steps/`, one file per step, each registering itself |
| `pipeline/live` | `Draft`: cleans up long dictations in blocks while they are spoken, and joins the blocks at the end |
| `pipeline/teacher` | The nightly review's own pipeline: the same step blocks, registered in lists of its own so the two can grow apart. `text_steps.rs` registers its text steps and `audio_steps.rs` its audio steps; `isolate_speech` runs those audio steps on a recording and `compose` the text steps on its words |
| `pipeline/record` | `StepRun`: a step record, saved with the dictation as `steps` (see below) |
| `services` | What steps are built from: `Settings`, the `Vocabulary` snapshot (dictionary, snippets, terms, examples), the `LanguageModel`, and the `RewriteCircuit` |
| `pipeline/audio` | The audio stage: the `AudioStep` trait and `steps/`, one file per step, each registering itself. Its one step, `speech`, raises quiet audio, runs the voice detector and cuts to where someone spoke |
| `pipeline/recognize` | The recognition stage, one recogniser and no steps: `Live` recognises a recording piece by piece, at pauses, while it is still being made, running each piece through the audio stage first (`pieces.rs`), or feeds a streaming model the untrimmed audio as it comes (`stream.rs`) |
| `format/*` | The deterministic formatter, one file per pass |
| `llm/` | `rewriter.rs` (the `Rewriter` trait), `chat.rs` (the Ollama/OpenAI-compatible client), `prompts.rs`, `vetting.rs` (checking answers), `fakes.rs` |
| `asr/` | `recognizer.rs` (the `Recognizer` trait), `shared.rs`, `isolate.rs` (the speech step's rule), `prompt.rs`, `phantom.rs` (phantom-phrase guard), `remote.rs` (server client), `fakes.rs` |
| `native/` | On-device recognition through the transcribe.cpp library, loaded at run time: `ffi.rs` and `api.rs` (the C interface), `runtime.rs` (loading it per backend), `engine.rs` and `recognizer.rs` (the `Recognizer`), `stream.rs`, `detector.rs` (the voice detector), `devices.rs`, `words.rs`, `strings.rs`, `status.rs` |
| `catalog` | Pinned model list, download with resume and checksum |
| `store/` | SQLite, one file per table or concern: `schema.rs`, `dictations.rs`, `recordings.rs` (recording names and the write-ahead log checkpoint), `attempts.rs`, `retention.rs`, `dictionary.rs`, `replacements.rs`, `snippets.rs`, `notes.rs`, `suggestions.rs`, `review.rs`, `examples.rs`; settings and rules in `mod.rs` |
| `learn`, `diff` | Word alignment, finding corrections worth keeping, word error rate |
| `teacher` | The nightly review, learning from edits, training export |
| `context` | Sorting apps into categories, paste keys, clipboard restore delay |
| `settings` | Every setting and its default |
| `audio`, `http` | Sample conversion, trimming, WAV, chimes; a small blocking HTTP client |
| `recording` | The stored recording format: lossless FLAC (`flacenc` to write, `claxon` to read), still reading WAV, and WAV for playback |
| `trace` | One private `Trace` per dictation, with request metadata, stage timings (`Span`) and step records (`StepSpan`) |
| `job` | `Job`: work on a thread of its own that can be polled, waited for, or dropped to cancel it |
| `testing` | Helpers for tests in this crate and `application` (a sample dictation, temporary folders, a scripted HTTP server, test audio); built only with the `fakes` feature |

`desktop`:

| Module | Role |
| --- | --- |
| `wiring/` | The composition root: `startup.rs` (the `Library`, the `Controller`, the device probe, the runtime folder), `engines.rs` and `diagnosed.rs` (`Engines`), `mod.rs` (`Desktop`) and one adapter file per service trait |
| `worker/` | The worker thread, the single owner of the `Controller`: `mod.rs` (`Shared`, `start`), `queue.rs` (sending messages, quitting, releasing the models at exit), `key_poller.rs` (the keyboard thread), `run.rs` (the loop), `housekeeping.rs` (tidying storage once at start), and one handler per message beside it (`input.rs`, `reload.rs`, `teacher.rs`, `startup_toggle.rs`, and `idle.rs` for a quiet channel), joined by one `match` |
| `commands/` | The Tauri commands, one file per feature: `settings.rs`, `status.rs`, `updates.rs`, `history.rs`, `insights.rs`, `vocabulary.rs`, `notes.rs`, `rules.rs`, `models.rs`, `review.rs`, `preview.rs`, `bar.rs`, `diagnostics.rs` |
| `shell/` | Windows and menus: `bar/` (placing and showing the bar, `pointer.rs` for click-through), `main_window.rs`, `tray.rs`, and `menu.rs` (the macOS app menu) |
| `diagnostics/` | The diagnostics log and the support file |
| `updates.rs` | In-app updates on macOS |

`os` has one module per device: `capture` (microphone and speaker), `keys`, `typing` (clipboard and pasting; `clipboard.rs` keeps what to restore), `focus` and `sound` (muting). Where the operating systems differ, each has its own file (`windows.rs`, `macos.rs`, and `linux.rs` or `other.rs`), each implementing the same few functions, and `mod.rs` picks one with `#[cfg]` on the `mod` declaration and `use self::<os> as platform`. `desktop` does the same for the bar (`shell/bar/`) and crash reports (`diagnostics/`).

## Threads

Three threads matter, all started in `desktop/src/worker/`.

1. **UI thread.** Tauri's event loop and webviews. Commands from the UI (`desktop/src/commands/`, mirrored one-to-one by `packages/ui/src/shared/api.ts`) run here or on Tauri's async pool, and use the UI's own database connection (`Shared::library`).
2. **Keyboard thread** (`key_poller.rs`). Polls the key state every 12 ms. When it changes, the `Tracker` turns it into `Down`, `Up` and `Released` edges and sends them to the worker. It does not read keys at all on Wayland.
3. **Worker thread** (`run.rs`). Owns the microphone, the models and the `Controller`, with its own database connection. It waits on a channel for input events, settings reloads and "run the teacher". With nothing to do it sends a `Tick` (every 100 ms while recording or processing) to drive tap timeouts and the 20-minute limit, and once a minute checks whether the nightly review is due.

Model downloads and Ollama pulls run on their own short-lived threads and report progress as events. At start, `housekeeping.rs` runs one more short-lived thread: it deletes model files the catalog no longer lists, compresses WAV recordings to FLAC one at a time with a pause between each, stopping if the app quits, and then checkpoints the database's write-ahead log. The mute call and the clipboard restore also run off-thread.

`Shared::send` counts each input event it queues in `queued_inputs`, and the worker counts it off when it takes the event. A review starts only when no input is queued, and between dictations it checks that none has arrived since and that `quitting` is not set, so a review yields as soon as you want to dictate or quit. The message handlers return whether to run a review afterwards: `Review::Forced` for the "run the teacher" message, `Review::Due` from the once-a-minute idle check, which also applies the retention setting and, if asked, deletes recordings the teacher has transcribed (a week after the dictation, or at once).

The app starts a second instance only to talk to the first one: `speechify --toggle` sends the bar-click event and `--cancel` sends cancel (`tauri-plugin-single-instance`). Launch at login passes `--background`, which keeps the main window hidden and leaves the app in the tray.

## The dictation, key-down to paste

1. The keyboard thread sees the push-to-talk chord held. The OS layer reports modifiers with their side, so a shortcut can be Right Shift alone while plain Shift matches either side. `Tracker` emits `Down(PushToTalk)`. Extra keys are accepted only when they extend the shortcut into another one (Ctrl+Meta into Ctrl+Meta+Space). Ctrl+Meta+Left is somebody else's shortcut. A shortcut made only of modifiers is also how people type capitals, so it goes down only after 150 ms held alone (`SETTLE_MS`), or as Down and Up together when let go cleanly sooner, so double-tap still works. A foreign key within those 150 ms means typing: nothing starts, and the press is spent until its keys are let go. Once settled it is dictation, and later keys are ignored as for any shortcut. The chime, mute and Listening bar come as soon as it settles; a tap let go sooner stays quiet unless its second press locks hands-free. Keys held when the tracker is built or when Settings stops pausing shortcuts (while it records one) are spent too.
2. The worker feeds the event to `Controller::handle`, which passes it to `Session::handle` and gets back effects: `Start` and `Mode`. It runs each through its handler.
3. `Controller::start` asks the `Platform` for the focused window (`Target`: app, process, title) before anything else can take focus, opens the microphone, optionally mutes output, plays the start chime and calls `Engines::warm`, which nudges Ollama so its model is loaded by the time you stop.
4. The bar shows "listening". Capture sends a loudness value about 20 times a second for the waveform. On every `Tick` while recording, `Controller::listen` asks for the audio recorded since the last call (`Microphone::recorded`) and hands it to `pipeline::recognize::Live`. Dictation's default model, Parakeet Unified, streams: every 480 ms of new audio goes to it untrimmed, as it comes, and each sentence it settles on becomes a piece (see "Streaming models" below). Only a recogniser that does not stream is cut at pauses: when the voice detector finds a pause of 400 ms or more after at least 3 s of new audio, everything up to the middle of the pause is trimmed and recognised there and then (see "Recognising while recording" below).
5. Key-up of the chord after at least 500 ms gives `Stop`. Under 500 ms it is a tap: the session waits 500 ms for a second press, which locks hands-free, and discards the recording otherwise.
6. `Controller::process` shows "processing". For Command Mode it first reads the selection by copying it.
7. `pipeline::run_live` finishes recognition. On the streaming path it feeds the audio since the last feed, untrimmed, and finalises the stream. On the pause-based path it recognises what is left since the last pause (for a short dictation, all of it): it trims silence, builds the glossary from the dictionary, and calls the recogniser; trimming also applies when a broken stream is recognised again as a whole recording. Pieces that come out empty or as phantom phrases are dropped. It sorts the target into a `Category`.
8. `pipeline::compose` makes the text through the text stage (see below). Command Mode instead sends the selection and the instruction to the rewriter.
9. `Controller::deliver` checks `FocusedApp::focus`. If the focus is clearly not a text field, the bar shows a copy card. Otherwise it calls `Paster::paste` with the paste keys for the category and OS. A failed paste also shows the card.
10. `paste` puts the text on the clipboard (excluded from clipboard history where the OS supports it), waits for modifier keys to be released, sends the paste keys, and restores your previous text clipboard after a delay if nothing else was copied in the meantime.
11. If "press enter" was said, Enter is sent.
12. `Controller::remember` first prunes history (and its recordings) by the retention setting. Unless history is off, it then saves the recording as FLAC if recordings are kept, and writes the dictation row. The bar shows a check and the word count.

`compose` runs the text stage. Every step is a `TextStep`: text in, text out, with the dictation's `TextContext` beside it (the destination's category, its part: `Part::Dictation` for a dictation cleaned in one go or `Part::Block` for one block, the words as spoken, and the counters below). Steps register themselves with `inventory::submit!`, and `TextChain` builds them from the `Services` and folds the text through them in priority order:

```
priority  step            what it does                                   skipped when
  10      press_enter     strips a final "press enter", remembers it      not the last block; setting off
  20      restart         repairs restarts; updates the spoken words      raw mode; code or terminal
  30      collapse        collapses runs of spaces within each line       raw mode; code or terminal
  40      fillers         removes um, uh, you know                        raw mode; code or terminal
  50      backtrack       applies spoken corrections ("no, I mean")       raw mode; code or terminal
  60      spoken          spoken punctuation and line breaks              raw mode; code or terminal
  70      numbers         number words to digits                          raw mode; code or terminal
  80      lists           numbered and bulleted lists                     raw mode; code or terminal
  90      language_model  asks the model to clean up the spoken words;   model off, unreachable, cooling,
                          on success its answer replaces the text         or fewer than min_words
 100      regroup         regroups digits (lakh or million style)         raw mode; code or terminal
 110      spelling        British or American spelling                    raw mode; code or terminal
 120      replacements    dictionary corrections and snippets             never
 130      tidy            spacing, capitals, punctuation                  raw mode; code or terminal
 140      style           the destination's style (formal for a block)    raw mode; code or terminal
 200      joined_style    the style once more over joined blocks (Whole)  code or terminal
```

The model gets the spoken words (after `press_enter` and `restart`), not the rule-based text, so when it succeeds the rule steps' output is replaced and only the steps after it run on its answer. When it is off, fails or answers off the rails, the rule-based text goes on and the reason is kept as the fallback. Raw mode skips a step only when the model did not rewrite the text, which matters for a live block whose cleanup was switched to None while the model ran. The brief carries the style, category, locale, the focused app and title, the vocabulary and up to three worked examples.

A step with `Scope::Part` runs on each block and on a dictation cleaned in one go; a step with `Scope::Whole` runs once on the joined blocks. The chain stops when the spoken words are empty or the model's vetted answer was empty. Each step adds to `TextContext::edits` (the "fixes made" figure) and the replacements it fired (counted as dictionary and snippet use). The chain records each step's start, duration and text before and after, and whether the step changed the text (`changed`); a step that changed nothing keeps its timing but stores empty text. The audio chain records its steps the same way, with stage `audio` and the sample counts before and after in place of text, and `changed` comparing the samples themselves (normalising changes them without changing their count): `Live` collects them each time it runs a piece through the audio stage, and `Draft::steps` merges them with the text stage's. The dictation saves them as `steps`, beside the stage timings in `trace`. Lists of dictations (history, insights, the review) do not load them; `Store::steps` loads one dictation's.

### Capturing dictation metadata

The history row's measurements come from the dictation trace, not from values passed along by hand. To capture one, add a field such as `dictation.app = request.target.app.as_str()` to the existing function's `#[tracing::instrument(skip_all, fields(...))]` annotation. A value worked out inside the function is declared as a bare `dictation.words` and set with `tracing::Span::current().record(...)`. Keep the function inside the private dictation trace. Once its span closes, `Trace::metadata()` reads the field as `words`. If several spans supply the same key, the last one to close wins.

| Function | Captures |
| --- | --- |
| `hear` (`speech`) | clock, target, category, command flag, recording length, speech model, speech time |
| `clean_up` or `command` (`cleanup`) | words, whether the model rewrote it, the model, fixes |

`recorded` turns them into the `Dictation` the pipeline returns, and adds the spoken and typed text. `asr_ms`, `rewrite_ms` and `total_ms` come from the stage timings of the same trace. The saved timing spans omit `dictation.*` fields, so the window title stays out of the timeline.

## Data model

One SQLite file, `speechify.db`, in the app data folder. The schema is the `SCHEMA` constant in `packages/core/src/store/schema.rs`, created with `IF NOT EXISTS`. Settings use partial JSON with defaults for every field, so older files keep loading.

| Table | Holds |
| --- | --- |
| `kv` | Settings (JSON), category rules, `teacher_last_run`, `teacher_last_report` |
| `dictations` | One row per dictation: time and UTC offset; app, process, title, category; Command Mode flag; `duration_ms`, `speech_ms`; `raw` and `text`; `words`; `rewritten`; speech and rewrite model names; `asr_ms`, `rewrite_ms`, `total_ms`; `outcome` (pasted, copied, cancelled, failed); `fixes`; the audio file name; `edited`; the teacher's `teacher_raw`, `teacher_text`, `teacher_wer`, `reviewed_at`; `flagged`; `heard` (JSON: each recognised word with its probability); `trace` (JSON: the stage timings); `steps` (JSON: the step records, read only by `Store::steps`) |
| `dictionary` | `heard`, `term`, `source` (manual, edit, teacher), `hits`; unique on the pair. An empty `heard` is a plain word |
| `forgotten` | Corrections the user deleted, so they are not suggested again |
| `snippets` | `trigger` (unique), `expansion`, `hits` |
| `notes` | Title, body, update time |
| `suggestions` | Corrections seen but not yet seen `learn_after` times, with a count and a status |
| `examples` | Worked examples: category, `raw`, `gold`. The newest 200 are kept |

Next to the database, in the same folder: `audio/` (16 kHz mono FLAC files; recordings from before FLAC are WAV until the app compresses them after it starts), `models/` (GGUF files; files of models the catalog no longer lists are deleted at start), and `training.jsonl` once you export. The folder is the one Tauri picks for the identifier `org.sumedhbhat.speechify`: `%APPDATA%\org.sumedhbhat.speechify` on Windows, `~/Library/Application Support/org.sumedhbhat.speechify` on macOS, `~/.local/share/org.sumedhbhat.speechify` on Linux.

Times are stored as Unix seconds plus the local offset at the time, so day boundaries in Insights and the nightly schedule follow the user's own clock.

## Recognising while recording

`pipeline::recognize::Live` recognises the recording in pieces while it is still being made, so when the user stops only the words since the last pause are left.

- A piece ends only in a pause the voice detector found: at the middle of a silence of at least 400 ms, once the piece is at least 3 s long, or, after 20 s without such a pause, at the longest silence there is. Never inside a word.
- Each piece is normalised, trimmed and checked for phantom phrases on its own. Whisper is given the end of the text so far as its prompt, so it carries on in the same style.
- A recogniser without a voice detector (a remote server) gets the whole recording at the end; `Live` stops asking for audio once it knows.
- The worker thread never recognises a piece itself. It finds the cut, then hands the piece to a `job::Job` on a thread of its own, holding another handle on the same model (`asr::Shared`, which lets one thread at a time use the model). Later ticks collect the words, so key events never wait for a piece. A cancel drops the job, which sets its stop flag; transcribe.cpp checks it between decoding steps (it cannot stop in the middle of the encoder), and the answer is thrown away. A key-up stops the microphone straight away and then waits only for the piece already under way, since its words are needed, before recognising the rest.

When the language model is on, `pipeline::Draft` does the same for cleanup: once at least 40 words ending in a full sentence have been recognised, they are cleaned up as a block while the user goes on speaking. The model sees the end of the text cleaned up so far, so it can carry on a numbered list. Blocks are joined (list items on their own lines) and the destination's style is applied once to the whole, so a style that drops the closing full stop does not drop one in the middle. Command Mode is never cleaned up early: the instruction only means something whole.

The model is asked on a thread of its own too. That thread runs the block's steps with the settings of the moment and stops right after the step that rewrote it, handing back the text and `TextContext`; when no step rewrote it (the model was off, cooling, failed or answered off the rails), it finishes the block with the rule-based steps and that text is kept as it is. When a rewritten block lands, `Draft` runs the remaining steps on it once, with the settings current at landing, the vocabulary from when the block started and no model, so a change of spelling or number grouping while the user speaks still applies. The style does not change: a block always takes the formal style, and the destination's style is applied to the joined blocks by `joined_style`. The landing also uses the destination's category at that moment and formats an accepted answer even if cleanup was switched to None meanwhile, so a destination that became a terminal keeps the answer literal and any other gets the current spelling. A cancel forgets the block. A key-up waits for its answer, which it would need anyway. When the worker stops, `Models` waits (up to `RELEASE_WAIT`, and the exit path a little longer) for a piece still under way to release the model, so that the model is freed before the process exits (Metal checks at exit that nothing is left on the GPU).

### Streaming models

Dictation always uses Parakeet Unified (`catalog::dictation()`), a model trained to recognise speech as it arrives rather than a finished recording (`streaming: true`). It is the only dictation model in the catalog and there is no setting to choose another. The nightly review always uses Whisper large-v3 (`catalog::teacher()`), the catalog's only other model. A remote speech server, when set, still replaces the local dictation model.

`Live` notices a streaming recogniser (`Recognizer::streams`) on its first tick and then does not look for pauses at all. Every 480 ms of new audio goes to the model through transcribe.cpp's stream API (`transcribe_stream_begin`, `_feed`, `_finalize`), on a job thread like a piece. The model reports the text it has settled on, which later audio cannot change. Each settled sentence, once the next one has begun, becomes a piece, so `Draft` cleans up blocks the same way. On key-up only the audio since the last feed is left: it is fed, the stream is finalised (which flushes the model's one-second lookahead), and the final text is used.

- The finalised text is the model's last word. If it no longer begins with the sentences handed out while recording, the transcript is marked `revised` and the whole dictation is cleaned up again, as after a "scratch that".
- If feeding fails, or ending the stream does, the whole recording is recognised again at the end with the same model (streaming models also work on a finished recording).
- A model more than 4 s behind the speaker (`BEHIND_MS`) cannot keep up, as on a laptop CPU. It is given up the same way, so the wait after key-up is one run over the recording rather than however long the model needs to catch up.
- A cancel drops the feed in flight, and the abort callback stops it at the next decoding step. A stream left unfinished is reset before the model is used again.
- The voice detector still runs on each fed chunk, only to count the speech (words per minute, the phantom check).

Parakeet Unified re-encodes 5.6 s of left context plus 1.04 s of lookahead for every 1.04 s of new audio, about seven times the work of recognising the recording once, so it is marked `wants_gpu`.

## Speech recognition

`packages/core/src/native/` loads the transcribe.cpp runtime (`runtime.rs`) with `libloading`, from the directory `desktop/resources/native` (bundled into the installer). A debug desktop build uses `SPEECHIFY_NATIVE_DIR` instead when it is set; release builds always use the bundled runtime. It declares the C structs the runtime uses, with spare space at the end of each, and checks the ABI at load time. One binary uses the CPU, Vulkan or Metal backend depending on the machine. `scripts/fetch-native.py` downloads the pinned wheel (version 0.4.1) for the platform and verifies its SHA-256 before unpacking.

The device setting is "auto", "cpu", "vulkan", "metal" or "cuda". With "auto" the runtime picks its preferred device. If that turns out to be a virtual-machine Metal device ("paravirtual"), which produces garbage, the model is reloaded on the CPU. The runtime registers its backends once per process, so switching from CPU to a graphics device needs a restart of the app; the error says so.

`Recognizer` is the trait the pipeline sees. `native::Engine` and `asr::Remote` (an OpenAI-compatible `/audio/transcriptions` server) implement it.

## The teacher loop

`Controller::review_if_due` is called by the worker. Every minute it checks `teacher::due`: the teacher is enabled, the local hour is at or past the set hour, and it has not run today. It also requires the app to be idle and retention not to be "never". If nothing is waiting for review, it records the run and returns without loading anything.

Otherwise `Engines::teacher` loads the larger speech model on the same device as live dictation and, if the server has it, the larger language model. `teacher::review` then goes through up to `batch` pending dictations (those with audio, not yet reviewed, pasted or copied):

```
for each dictation, oldest first
  stop if the user wants to dictate
  load audio ─▶ teacher transcribes ─▶ WER against the everyday transcript
             ─▶ compose(teacher words, rewrite always on) = the ideal text
             ─▶ save_review
  corrections(everyday raw, teacher raw) ─▶ suggest(); at learn_after, accept into the dictionary
  gold = user's edit, else ideal; if it differs from what was typed ─▶ add_example
```

When the run ends, the teacher's models are released. `learn_from_edit` is the same machinery, triggered by editing a dictation in History, and it accepts a correction at once.

## The interface

`packages/ui/src/` is plain TypeScript with no framework, in four kinds of module:

- **Shell**, the files directly in `packages/ui/src/`: the entry points `main.ts` and `bar.ts`, and `app.ts`, the sidebar and page host.
- **Pages**, `pages/*.ts`: the nine pages (Home, Insights, Dictionary, Snippets, Style, Notes, Models, Learning, Settings).
- **Features**, `features/<name>/`: parts with their own state that a page or the shell uses. `features/history` is the history list on Home (with `timing.ts`, its timing lines), and `features/bar` draws the floating bar. Others use a feature through its `index.ts`.
- **Shared**, `shared/`: `api.ts`, the contract with the Rust side (one function per Tauri command and one listener per event); `deps.ts`, through which everything else receives `api`, so the tests give it fakes (`packages/ui/tests/fakes.ts`); the settings store; and the controls, charts, formatting and DOM helpers.

Imports go down from shell to pages to features to shared. A page uses a feature's `index.ts` and helpers in `shared/`. A feature uses only itself and `shared/`. `shared/` uses only `shared/`. Only `shared/api.ts` imports `@tauri-apps/*`.

The bar is its own window (`packages/ui/bar.html`), transparent, always on top, not focusable. Its size follows its state so it never covers more of the screen than it needs: 220 by 48 at rest, taller for notices and the copy card. It is placed at the bottom centre of the monitor's work area.

## Adding a speech model

1. Find the GGUF file in the handy-computer Hugging Face collection (`<id>-gguf`, file `<id>-Q8_0.gguf`) and pick a commit hash. Never point at `main`.
2. Add a `Pin` to `PINS` in `packages/core/src/catalog.rs` with the id, display name, revision, SHA-256, exact byte size, `wants_gpu`, and a one-line note.
3. Run `cargo test -p speechify-core catalog`. `catalog_is_consistent` checks the checksum length, that the URL is pinned, the size, and that the default model ids in `Settings` exist.
4. The Models page lists whatever `catalog::models()` returns, so no UI change is needed. If the new model needs a newer runtime, update the version and wheel hashes in `scripts/fetch-native.py` and the struct mirrors in `native/ffi.rs`.

## Adding a formatter rule

1. The rule's logic goes in `packages/core/src/format/`, in the pass that owns the behaviour or a new file declared in `format/mod.rs`. A pass takes text and `&mut Edits` and returns text. Increment the matching counter in `Edits` for each change, and add a field there if it is a new kind of change. `Edits::total` is the "fixes made" figure.
2. A step runs it: copy a file in `packages/core/src/pipeline/text/steps/` (for example `fillers.rs`), declare it in `steps/mod.rs`, and fill in its `STEP`: a name, a priority and a scope. The file ends with `inventory::submit! { DictationStep(STEP) }`. The priority places it in the chain (see the table above): before 90 means it only shapes the rule-based text, after 90 means it also applies to the language model's answer. The step decides for itself when to do nothing, by reading its settings and the `TextContext`.
3. If the nightly review should use it too, add `TeacherStep(<step>::STEP)` to `packages/core/src/pipeline/teacher/text_steps.rs`. The teacher runs part-scope steps only, since it never cleans up in blocks.
4. Write the tests first, as input and output pairs, in the pass's file under `packages/core/tests/behaviour/format/` (a new pass gets a new test file there and a `mod` line in `packages/core/tests/behaviour/format/mod.rs`). Include cases the rule must leave alone. The corrections and list passes show how: a table of ordinary sentences that must come out unchanged.
5. If the language model could do the same job, add a sentence to `cleanup_prompt` in `llm/prompts.rs`.
6. Run `cargo test -p speechify-core` and `npx moon run core:coverage` with the test fixtures loaded (see [Testing](../README.md#testing)). The change also runs the performance gate on the pull request, so check the scenarios in its comment.
