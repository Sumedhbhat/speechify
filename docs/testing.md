# Testing

## Commands

```
bash scripts/fetch-test-fixtures.sh   # speech runtime + two test models (46 MB and 90 MB), writes .build/test-env.sh
source .build/test-env.sh
cargo test --workspace --locked       # Rust tests
npm test                              # interface tests (Vitest, jsdom)
npx moon run core:coverage application:coverage os:coverage desktop:coverage ui:coverage
npx moon run application:coverage    # one part of the coverage gate
npx moon run :lint :test :build --affected --downstream deep   # only what your uncommitted changes reach
npm run e2e:ui                        # choose and watch Playwright scenarios (see End-to-end tests)
```

On Windows run the script under Git Bash and pass `python`: `bash scripts/fetch-test-fixtures.sh python`.

`fetch-test-fixtures.sh` runs `fetch-native.py`, then downloads two models pinned by revision and SHA-256 and cached in `.build/models`: Whisper tiny.en (Q8_0, 46 MB) and Parakeet TDT/CTC 110M (Q4_K_M, 90 MB, the only small model that reports per-word confidence). It writes `.build/test-env.sh`, which sets `SPEECHIFY_NATIVE_DIR`, `SPEECHIFY_TEST_MODEL` and `SPEECHIFY_TEST_TOKEN_MODEL`. Rerunning it is cheap: files that match their checksums are not downloaded again.

The speech-engine tests in `packages/core/tests/behaviour/native.rs` (for `packages/core/src/native/`) run against the real runtime and those models, using `packages/core/tests/fixtures/jfk.wav`. Without the variables they skip, unless `SPEECHIFY_REQUIRE_NATIVE=1` is set, in which case they fail. CI and `core:coverage` set it, so a missing runtime cannot pass quietly.

Useful narrower runs:

```
cargo test -p speechify-core format        # the formatter
cargo test -p speechify-application session
npx vitest run --root ui tests/format.test.ts
npx vitest                                 # watch mode
```

## Where tests live

Tests never sit in source files. There are three layouts: behaviour tests (`core`, `application`), integration tests against public seams (`os`, `desktop`), and child-module tests (`perf`, `bench`):

**Behaviour tests (`core`, `application`).** `packages/core/tests/behaviour/` and `packages/application/tests/behaviour/` are each one Cargo integration test target. `main.rs` declares one module per file, and the files mirror `src/`: the tests for `packages/core/src/format/numbers.rs` are in `packages/core/tests/behaviour/format/numbers.rs`. Integration tests compile the crate the way its users do, so they reach only what is public. That is the point: a test breaks when behaviour changes, not when a private function is renamed or a file is split. All of a crate's tests share one target because each file in `tests/` would otherwise be its own binary linking the whole crate.

They still need two things outside the public API:

- **Fakes.** Each crate lists itself as a dev-dependency with its `fakes` feature on (`dev-features: { core: ["fakes"] }` in `packages/core/moon.yml`, `application: ["fakes"]` in `packages/application/moon.yml`), so `Fixed`, `Scripted`, `packages/core/src/testing.rs` and the test-only accessors are built for the tests.
- **Internals some tests still reach.** A private item a test calls carries `#[cfg_attr(feature = "fakes", visibility::make(pub))]` ([`visibility`](https://crates.io/crates/visibility)): public in test builds, private in the app. A private field a test reads gets an accessor in a `#[cfg(feature = "fakes")] impl` block at the end of its file. `grep -rn 'visibility::make\|cfg(feature = "fakes")' packages/core/src packages/application/src` lists every such dependency. There are about 77 today. Each one is debt: the test pull requests that harden the rewrite should cut the list down by testing through the public API instead, and no change should add to it.

Test-only helpers shared by several test files are `pub(crate)` items in a test file (for example `Talker` in `packages/core/tests/behaviour/asr.rs`), or in `packages/core/src/testing.rs` when `application`'s tests need them too.

**Child-module tests (`perf`, `bench`).** These are in the crate's `tests/unit/` folder, mirroring `src/`, and the source file ends with the only line that points at them:

```rust
#[cfg(test)]
#[path = "../tests/unit/perf.rs"]
mod tests;
```

That makes each test file a child module of the code it tests, so it can reach private functions, which also ties it to them. Each layer moves to behaviour tests when it is rewritten. The interface's tests are in `packages/ui/tests/`.

`packages/os/` and `desktop/` are the exception: they have no `tests/unit/` and no stub. Their tests are integration tests in `packages/os/tests/*.rs` and `desktop/tests/*.rs`, which Cargo builds as separate crates, so they can only use what the crate makes public: `os`'s functions and types, and for `desktop` the three functions in `desktop/src/lib.rs` (`context`, `launch`, `run`, which `main.rs` calls) plus Tauri's own public API. They check what a user or the rest of the system sees: command names and their JSON, events, windows, the tray menu, files in the data folder, keys and text that reach the focused app, the clipboard, what the microphone records and the speaker plays. Renaming or moving anything inside either crate does not break them. Each test file is its own process, which matters because they set environment variables. `desktop/tests/app.rs` has `harness = false` (set through `test` in the `moon.yml` metadata): a Tauri app needs the main thread.

Neither Cargo nor Clippy has a lint for this, so an [ast-grep](https://ast-grep.github.io) rule does it: `tools/lint/rules/tests-in-src.yml`, configured by `sgconfig.yml` at the root. It fails if anything compiled only for tests appears under a `src/` folder: `#[test]` and `#[tokio::test]` (with or without arguments), inner attributes such as `#![cfg(test)]`, and any `cfg` or `cfg_attr` that names `test`, such as `cfg(test)` or `cfg(all(test, unix))`, other than the three-line stub pointing into `tests/unit/`. `cfg(any(...))`, `cfg(not(...))` and any condition containing `not(test)` are allowed, and the stub's path must be `../` steps followed by `tests/unit/`, so code under `cfg(any(test, feature = "fakes"))` passes, because the `fakes` feature also builds it: those are the doubles `application`'s tests import from `core`. Every Rust project's `lint` task runs `ast-grep scan` on its folder and `ast-grep test` on the rule's examples in `tools/lint/rule-tests/`. Run `npx ast-grep scan` to check the whole tree.

## What is tested, and how

- **`packages/core/`**: behaviour tests in `packages/core/tests/behaviour/`, one file per module. The formatter passes are tables of input and output pairs. The HTTP client, the model download and the Ollama calls run against a small local test server (`packages/core/src/testing.rs`). The SQLite store runs in memory.
- **`packages/application/`**: behaviour tests in `packages/application/tests/behaviour/`, one file per block. `dictation/session.rs` drives the state machine with explicit timestamps, so hold, tap, double-tap and the 20-minute limit are tested without sleeping. `dictation/controller.rs` runs whole dictations through a fake `Platform` and the fake engines that `core` exports behind its `fakes` feature. The interface's operations (`library.rs`, `history.rs`, `review.rs`, `models.rs`, `preview.rs`) run against a database in a scratch folder, and the language model server and download progress against `core`'s local test server and a fake fetch.
- **`packages/ui/`**: Vitest with jsdom. `packages/ui/tests/fakes.ts` provides a fake `api` and fake events, so each page and the bar are tested as DOM without Tauri.
- **`packages/os/` and `desktop/`**: tested against real devices on Linux, each test process with a private display, sound server and session bus, so nothing reaches the desktop it runs on. `packages/os/tests/support/mod.rs` starts `Xvfb`, a `pulseaudio` with two null sinks (the microphone is the monitor of one, `room`, so tests "speak" by playing into it with `pacat`; the speaker is the other, recorded with `parec`) and writes an ALSA configuration that points at them. An X11 test window plays the focused app: it records the keys it receives, reads the clipboard on Ctrl+V and copies on Ctrl+C. Keys are pressed with XTest, which `XQueryKeymap` sees like real presses. PipeWire's `wpctl` is a script on `PATH`; `pactl` is real. `desktop/tests/app.rs` launches the real app in-process, calls commands through Tauri's IPC with JSON exactly as the interface does, and clicks tray items over D-Bus as a desktop panel would (it registers a `StatusNotifierWatcher` and sends `com.canonical.dbusmenu` events). Speech runs through the test models padded to the catalog size of the models they stand in for, or through a local HTTP server that answers the speech, language model, model download and update feed requests. `desktop/tests/launches.rs` starts the built `speechify` binary, each in its own session, for what needs a separate process: `--version`, the device probe, a foreground start in a Wayland session, `--toggle`, and a log folder that cannot be created. Both need the test fixtures (`.build/test-env.sh`). The tests are Linux-only; on Windows and macOS these files compile to nothing.
- **`tests/e2e/`**: the Speechify interface in Chromium with a seeded SQLite library per test. See [End-to-end tests](#end-to-end-tests).

## The coverage gate

Moon runs the coverage tools directly through `core:coverage`, `application:coverage` and `ui:coverage`. Load the test fixture environment before running `core:coverage`, as shown above.

| Part | Measured by | Requirement |
| --- | --- | --- |
| `packages/core/` | `cargo llvm-cov` | Report only while the layer-by-layer rewrite is in progress: `--show-missing-lines` lists uncovered lines without failing. The rewrite's test pull requests put `--fail-uncovered-lines 0` back, so every line is run by a test again before the stack merges |
| `packages/application/` | `cargo llvm-cov` | The same, counting only `packages/application/` lines |
| `packages/ui/src/` (TypeScript) | Vitest with V8 coverage | 100% of lines, functions, branches and statements (`packages/ui/vitest.config.ts`). `main.ts`, `bar.ts`, `shared/api.ts` and `env.d.ts` are excluded: they only wire real dependencies |
| `packages/os/` | `cargo llvm-cov` | Every line, except `packages/os/src/capture/device.rs` (below) |
| `desktop/` | `cargo llvm-cov` | At most 53 uncovered lines, all listed below |

`packages/core/src/testing.rs` is excluded from the Rust measurement. The tools write HTML reports to `coverage/core/html/`, `coverage/application/html/`, `coverage/os/html/`, `coverage/desktop/html/` and `coverage/ui/`.

The `os` and `desktop` gates run on Linux, so code compiled only for Windows or macOS (the `#[cfg(windows)]` and `#[cfg(target_os = "macos")]` blocks: UI Automation and COM, CoreAudio muting through `osascript`, Accessibility checks, the macOS app menu, update checks, crash report summaries) is not measured. To run them locally you need `Xvfb`, `pulseaudio`, `pulseaudio-utils`, `libasound2-plugins` and `dbus-daemon`, plus the test fixtures.

What the `os` gate leaves out, `packages/os/src/capture/device.rs`, is the part of the cpal calls that no device on a Linux runner can reach: choosing the stream by sample format (ALSA through PulseAudio always offers 32-bit float, ALSA never reports 64-bit integers, and a device that offers only DSD is refused), cpal failing to list devices or to name a default device (its ALSA host never does), and the stream error callbacks.

The 53 lines `desktop` may leave uncovered:

- `desktop/src/worker/`, 32 lines. A dictation worker that has died: in `run.rs`, the controller cannot be built although the library opened a moment before (5), the message channel disconnecting, which cannot happen while `Shared` holds its sender (1), and the report after the worker panics (17); in `queue.rs`, a message sent after the worker stopped marks speech unavailable (6) and Quit exits directly because the worker is gone (2). One more line, `event,` inside the `matches!` in `input.rs` that drops stale shortcuts, is never counted by LLVM although tests reach that check nine times (1).
- `desktop/src/commands/`, 4 lines: the argument error that `#[tauri::command(async)]` generates for `get_status` (`status.rs`), `rewrite_status` (`models.rs`), and `check_update` and `install_update` (`updates.rs`), which take no arguments from the caller.
- `desktop/src/wiring/`, 10 lines. In `engines.rs`: the voice detector returning an error (1), a model still in use a minute after the worker stops (1), and a teacher model already loaded, which the worker always releases after a review (1). In `diagnosed.rs`: `DiagnosedChat::rewrite`, which nothing calls because the pipeline uses `rewrite_timed` (3). In `microphone.rs`: starting to record after Quit, which only a race reaches because the worker checks for Quit before each message (1). In `focused_app.rs`: a focused control known to be editable or not, which only the Windows and macOS probes report (2). In `paster.rs`: Shift+Insert pastes, chosen only on Windows (1).
- `desktop/src/shell/`, 3 lines: no pointer position while the bar is visible (`bar/pointer.rs`), and in `tray.rs` the tray menu failing to build and a tray menu item the app did not create.
- `desktop/src/diagnostics/mod.rs`, 2 lines: a panic while another thread is writing the log, and a poisoned log lock.
- `desktop/src/lib.rs`, 1 line: no log folder can be found, which the path resolver always finds from `HOME`.
- `desktop/src/updates.rs`, 1 line: restarting after an update installed, which needs a release signed with the real key.

If a change covers one of these, remove it from this list and lower `--fail-uncovered-lines` in `desktop/moon.yml` to match. If it adds a line no test can reach, add it here with the reason and raise that number by one.

The Rust HTML line totals can differ from the gate. The HTML reports show LLVM's mapped line coverage. The gate uses `cargo llvm-cov`'s uncovered-line check, which counts a line as covered if any function region spanning it executed.

You need `cargo-llvm-cov` 0.9.1 (`cargo install cargo-llvm-cov --version 0.9.1 --locked`) and the `llvm-tools-preview` component, which `rust-toolchain.toml` already lists.

A habit the code follows: a line that can only run when a test is about to fail (a `panic!` in a test helper) is written on one line with `#[rustfmt::skip]` so it is not counted as unexecuted code. See `text()` in `packages/core/tests/behaviour/pipeline/mod.rs`.

## CI

`.github/workflows/ci.yml` runs on pull requests and is reused by the release workflow on pushes.

moon decides what each run checks. On a pull request the first step of every Test job runs `moon query affected <base>:HEAD --downstream deep` and sorts the task ids it returns into the lint, test, end-to-end and coverage steps, each of which runs its list with `npx moon run`; a step with an empty list is skipped. Pushes to `main` and release branches run every task. `moon run --affected` is not used: it leaves out tasks reached only through a task dependency, such as `desktop:test` when only `ui:build`'s inputs changed. A pull request that only edits `docs/` or top-level Markdown runs none; one that changes `.moon/`, `tools/ci/` or `ci.yml` runs all of them. See [architecture.md](architecture.md#projects-and-their-gates) for which change reaches which task.

- **Test (ubuntu-24.04, macos-15, windows-2025)** uses Moon, which enforces layers and tags when it builds the project graph. It fetches the runtime and test models (cached by checksum), then runs the affected `test` and `build` tasks. On Linux, `tools/ci/check-graph.mjs` verifies that Moon's `dependsOn` entries match the local Cargo dependencies in the crate manifests that `npm ci` generated. Linux also runs the affected `lint` and `test-report` tasks, including Rust formatting, Clippy, the ast-grep rules, Prettier, and the report's Python tests. A pull request that only edits `docs/` installs the tools but builds nothing.
- **Tauri full coverage gate**: runs only after every Test job passed, then runs the affected Moon coverage tasks and uploads `coverage/` for 14 days. It prepares the native test fixtures when `core:coverage` or `desktop:coverage` runs, and installs the desktop build libraries, `Xvfb`, PulseAudio and its ALSA plugin when `os:coverage` or `desktop:coverage` runs. The Linux Test job installs the same packages for `os:test` and `desktop:test`.

The npm postinstall hook installs Playwright Chromium. When `e2e:run` is affected, each Test job runs the browser tests and uploads the HTML report with its traces as `e2e-report-<platform>-<attempt>`, even if a test fails. The Linux job also installs Chromium's system libraries before running the suite.

These three job names are required checks, so they always run; a job with nothing to do passes.

On a pull request, each Test job first checks that the branch contains the latest commit of its base branch, and fails with "This branch is behind main" if not. Rebase onto the latest base and push again. The `main` ruleset also requires a branch to be up to date before it merges, so a branch that falls behind after its checks passed has to be rebased again too. Stacked pull requests are checked against the branch they are based on, and their performance comment compares with that branch's tip and names it.

A new pull request run cancels the one it supersedes. Release runs always finish.

## End-to-end tests

Run these commands from the repo root on a fresh checkout. Use the Node and Rust versions in the [build guide](building.md).

```bash
npm ci
npm run e2e:ui
```

Playwright UI Mode groups cases by feature. Use the play button next to a case or group, or run the whole suite from the toolbar. The test tree shows which cases are running, passed, failed or have yet to run. Select a test to see its named steps. Select an action or assertion to inspect its locator, before-and-after page snapshots, click target and timing. The filmstrip shows screenshots of the run.

`npm ci` installs Chromium automatically. On Linux, use `npx playwright install-deps chromium` if Chromium needs system libraries. The browser tests run without a Speechify desktop window, speech runtime or model downloads.

```bash
npm run e2e                                             # run all cases headlessly
npm run e2e -- --grep Learning                           # run one feature headlessly
npx playwright show-report .build/e2e/report              # inspect a completed headless run
```

Open a test's trace from its HTML report. Local headless runs write raw traces under `.build/e2e/results/`. UI Mode keeps its traces under `.build/e2e/ui-results/`, so you can keep inspecting them during a headless run. For CI runs, unzip the `e2e-report-<platform>-<attempt>` artifact and pass the extracted report directory to `playwright show-report`.

To watch the browser run one test at a time, select the `slow` Playwright project and pass `--headed`.

```bash
npm run e2e -- --project=slow --headed
```

Slow mode adds a 300 ms pause after browser actions so clicks and typing are easier to follow. Add `--grep 'Model setup'` to watch a smaller group. For CI or an agent without a display, pass `--project=slow` and open the test trace from the HTML report.

### Browser line coverage

The Linux Test job records production TypeScript coverage from Playwright traces and requires at least 95% of statements, branches, functions, and lines. For a pull request, Diff Cover compares the LCOV report with the PR base and requires every added or modified executable line in `packages/ui/src/` to run in a Playwright case. Declarations and test files are excluded. NYC registers executable lines even in files Chromium never loads, so a new untested source file can fail the check. The CI step summary names missed lines. Download `typescript-e2e-coverage-<attempt>` for the full file-by-file `index.html` report and the PR's `diff.html`.

Run the same coverage tools locally from the repository root:

```sh
npx nyc --nycrc-path tests/e2e/nyc.config.json --silent -- true
SPEECHIFY_E2E_COVERAGE=1 npm run e2e
npx nyc report --nycrc-path tests/e2e/nyc.config.json
npx nyc check-coverage --nycrc-path tests/e2e/nyc.config.json --statements 95 --branches 95 --functions 95 --lines 95
```

Open `coverage/e2e/index.html`. The browser report measures the TypeScript run by the browser scenarios. The [coverage gate](#the-coverage-gate) provides separate Cargo and Vitest reports.

### How it works

Vite serves the interface source in development mode. Playwright creates a fresh Chromium context for each test and seeds a separate SQLite library from `tests/e2e/fixtures/library.json`. Tauri's `mockIPC` routes the UI's commands to a small Rust test adapter. The adapter calls the same application library operations as the desktop for history, learning, formatting and settings. Reloading a page opens the same test library, so a test can check what survived the reload. An installed Speechify keeps its own data. Cases for model failures and concurrent dictation use simulated desktop responses and events to verify the messages, controls, and retry behavior a user sees.

The fixture overlays the app's defaults. Unknown fields fail seeding, and each dictation needs `minutes_ago`. `cargo test -p speechify-e2e` checks the fixture against the storage types. Restart UI Mode after editing the Rust adapter so Playwright rebuilds it. The browser suite covers the seeded UI workflows in Chromium. Native WebViews, microphones, global shortcuts, model inference and pasting into other apps fall outside its scope. Application tests exercise dictation through fake platform and engine adapters.

## Performance and cleanup scenarios

On pull requests `ci.yml` measures performance when Moon says the change reaches `perf:measure`, and on pushes to `main` it always measures. Changes to `packages/core/`, `tools/performance/perf/`, the root `Cargo.toml`, the toolchain, the speech runtime pin, the report action, or the CI and Moon setup reach the gate. See [Projects and their gates](architecture.md#projects-and-their-gates).

A change limited to the interface, desktop shell, `packages/application/`, `packages/os/`, `tools/performance/bench/`, docs, or `Cargo.lock` skips measurement. Release branches skip measurement. When the gate is skipped, the nightly release reuses the previous `performance.json`, which still names the commit it was measured at.

The jobs run in this order:

1. **Test (ubuntu-24.04, macos-15, windows-2025)** also builds the `perf` binary (`tools/performance/perf/src/main.rs`, `moon run perf:release`) in release mode. On a pull request it builds `perf` a second time from the commit on `main` that the pull request is merged onto (the first parent of GitHub's merge commit), in a git worktree with the same target folder (if that commit has `tools/ci/cargo-manifests.mjs`, it generates that commit's manifests first, using this checkout's moon, wherever its crates are; an older commit that tracks its manifests builds as it is), and caches that build by commit and platform. If that build fails, the Test job still passes. When it fails on every platform, the comment names no commit of `main` and the full report says `main` was not compared; when it fails on some, the comment still names `main`'s commit, those platforms' columns show only this branch's values, and the full report names them as not compared. Both binaries are uploaded. It then compares the two binaries with `tools/ci/same-build.py`, byte for byte except for the two macOS fields below. On Windows both are linked with `/Brepro`, which replaces the link time and the debug signature MSVC writes into every `.exe` with a hash of its contents; without it no two Windows builds ever match. On macOS the comparison leaves out the `LC_UUID` and the code signature: the linker derives the UUID from temporary object paths before `strip`, and the ad-hoc signature hashes the page that holds it, so those 48 bytes differ between two builds of the same code while everything the program runs is compared. The signature must sit where the linker puts it, at the end of the file and after the load commands and the contents of every segment but `__LINKEDIT`, and both builds must pass `codesign --verify --strict`; otherwise they are compared byte for byte, or count as different. On a platform where the two builds are the same, only the pull request's build runs: `main`'s would run the same program on the same inputs, so the report compares that platform with itself and every difference is zero by construction. The Test job marks this with an empty `.build/perf-bin/same` in the uploaded binaries. Both builds would run with the pull request's speech runtime, models, Ollama and scenarios, so a change to one of those cannot show as a difference anyway.
2. **Measure (linux, macos, windows)** starts as soon as the Test job of its own platform passes, without waiting for the other platforms. On macOS it first turns Spotlight indexing off (`mdutil -a -i off`): sampled during a run, Spotlight's `mds_stores` and `mdworker_shared` took the CPU whenever `perf` started and wrote files, and one transcription took 17.6 s instead of 0.8 s; with it off, the slowest round of either build stayed under 1.8 s. Each platform is its own pair of jobs (`test-linux` then `measure-linux`, and so on) rather than one matrix, because a matrix job waits for every entry of the matrix before the next job starts. The pairs share their steps through YAML anchors. Each Measure job takes the binaries built on its own platform and runs `tools/performance/perf/run.sh`. It starts one Ollama and runs the pull request's build once to warm up, discarding the result, so neither build pays for the cold start. Then it runs the pull request's build and `main`'s build in turns, 5 rounds each (`PERF_ROUNDS`): main then branch, branch then main, and so on. It then asks `perf_report.py --needs-confirmation` whether any number differs beyond the rule below; if one does, it measures 5 more rounds of each into `confirm/`, starting with the other build so neither always goes first, and a change is reported only if those rounds show it too, in the same direction. Both get the pull request's `scenarios.json`. Each run measures three things:
   - **Transcription**: speech to raw text on `jfk.wav` with the default speech model. It reports the load time, the median time to text over 3 warm runs, the speed relative to real time, and the share of words wrong.
   - **Cleanup**: raw text to the typed text. It reports the rule formatter's time over every scenario, and the language model's typical and slowest call times. It also counts how many of the model's answers the app rejected, using the rules instead.
   - **Scenarios**: each case in `tools/performance/perf/scenarios.json` runs through the rules alone and through the default language model, with the real system prompt (`packages/core/src/prompts/cleanup.txt`), vetting and fallback. Results are grouped by `kind`: corrections, repetition, lists, paragraphs, fillers, formatting, and keep as said.

   The language model runs under Ollama `v0.40.19`, which `tools/performance/perf/fetch-ollama.py` pins by SHA-256, and is called through Ollama's own `/api/chat` with thinking off, the way the app calls it by default. `tools/performance/perf/run.sh` starts an Ollama of its own on port 8089 (`PERF_LLM_PORT`) with its models in `.build/llm/models`, one request at a time and a 4096-token context. The model runs on the CPU on every platform, as the gate always has: on Linux and Windows the fetch keeps only Ollama's CPU libraries, leaving out the CUDA and Vulkan ones, and after the pull `tools/performance/perf/run.sh` re-creates the tag through `/api/create` with `num_gpu` 0, the same name and weights with no layers on a GPU. Ollama has no server-wide switch for this, and a runner's virtual GPU can be several times slower than its CPU, which would make the numbers jump between runs. The digest is read before the re-create. CI uploads the server log on every run, so it shows which backend ran. CI gives each request 180 seconds instead of the app's 6, and sends short dictations to the model too, so the prompt is judged on its answers rather than on how fast the runner is.
3. **Performance report** waits for every Measure job, uses results only from those that succeeded in this attempt (so a rerun never reports an earlier attempt's artifact), and runs `.github/actions/performance-report` with one input, `target`:
   - `branch` (pull requests): compares the pull request with `main` measured in the same Measure jobs and adds a new comment to the pull request on every run, headed with the commit it measured and the commit of `main` it was compared with, so the comments read as a timeline of what each push changed. The comment is one table, `tools/performance/perf/perf_comment.md`: a column per platform, a row per timing and count, then a row per scenario group with the rules and the language model's passes. Each timing cell reads like `1310 ms (+14%), spread 16%`: this branch's value, its difference from `main` in brackets with ⚠️ or 🟢 beside it only when the rule below confirmed the change, then the larger of the two builds' spreads, the noise the change was judged against. Counts and error rates show their difference the same way, as `(+1)` or `(+0.4 pts)`. A platform whose `perf` build is the same as `main`'s is headed "same build as `main`" and shows `(+0%)`, because `main` was not run again there. Everything else goes in the run's job summary, which the comment links as its full report, laid out by `tools/performance/perf/perf_summary.md`; `perf_report.py` fills in the `$name` fields of these templates, so a wording or order change goes in a template, not the script.
   - `main` (pushes to `main`): saves the three platforms as the `performance-baseline` artifact, only when all three were measured. `release.yml` attaches it to the nightly release as `performance.json`. When there is none, because the gate was skipped or a platform was missing, `release.yml` copies `performance.json` from the newest earlier nightly that has one.

   The comment's table and the full report:
   - compare every number with `main` from the same job and runner. Timings use each side's second-fastest round, because a busy runner only ever adds time: on unchanged macOS code with Spotlight off, medians differed by up to 30% while the second-fastest rounds of time to text, the rules and the language model agreed within 8% (loading the model, which depends on what is already in the file cache, still differed by 31%). The second-fastest rather than the fastest, so that one unusually quick round cannot set the result; with 3 rounds it is the fastest. Counts and error rates use the median. The medians are not used for timings: a runner only ever adds time, so a build that ran fast in two rounds can run that fast, and judging by the median let three slowed rounds report a regression that was not in the code. It marks a change only when it is beyond ±10%, beyond a small absolute floor, and beyond twice the spread of each build's own 3 fastest rounds (a real change moves every round and leaves that spread alone; a noisy runner widens it), and when the rounds of the two builds separate: for timings, the 3 fastest rounds of one build all beat the 3 fastest of the other, because a slow round is the runner, and requiring every round to separate let one slow round of `main` hide a real 50% slowdown. On macOS, loading the speech model, which depends on the file cache and ranged from 200 to 1,590 ms within one job, must separate in every round, as must counts and error rates everywhere. A timing change is measured as the larger value over the smaller, for the ±10% margin and against the spread alike, so time to text and speed agree unless one of them misses its small absolute floor. Every change must then show again in the 5 confirming rounds. Resampling the rounds of 14 real Measure jobs in which both builds were the same program: the old rule (every round separated, one set, `~` for the rest) marked a false difference in 1.8% of macOS runs and showed `~` in 83%; this rule marks nothing on Linux and Windows and something in 0.1% of macOS runs. In the same data a real 30% slowdown of time to text is caught in 100% of Linux runs and 95% of Windows runs; macOS runners are noisy enough within one job that it is caught in about one run in five, while a 2× slowdown is marked on at least one row in 97% of macOS runs and 3× in all of them, never in the wrong direction. Each timing also shows a spread, the slowest of a build's 3 fastest rounds over the fastest, so the reader can see how much noise the change had to beat: the full report shows each build's spread beside its value, and the comment shows one, the larger of the two builds'. Every compared cell shows its difference from `main`, but only a confirmed change is marked; under the old rule most macOS comments marked a difference that was not there, so an unmarked percentage is the reading of one run, not a finding;
   - count a scenario as having started or stopped passing only when it passed in every round of one build and failed in every round of the other, so a language model answer that wobbles between rounds is not a change.

   The full report also lists those scenarios, shows every failing scenario with what was said and what came out (each cut to 300 characters), names any platform without results, and embeds a JSON summary for tools to read, before the models used, keyed by stable metric names such as `time_ms` and `llm_p90_ms`.

   Comparing with a nightly measured on another runner did not work: GitHub's shared runners come in faster and slower hardware, and on one Linux runner swap with no change to inference the rules pass took 2.0× as long, transcription 2.3× and the language model 3.0×. The runner's speed affects both builds in one job alike, so it drops out of the comparison.

   Rows are named for what they measure, not for a model, so changing a default keeps them comparable. The full report's footer names the models, and says when `main` was measured with different ones. `main`'s build uses its own default speech model but the pull request's cleanup model, because `tools/performance/perf/run.sh` serves only that one. The footer also says when the language model gave a scenario different answers between rounds of the same build, and which build. Counts and word error rates follow the same rule as timings: a change is marked only when the rounds of the two builds do not overlap, in both sets of rounds. At temperature 0 on one machine that should not happen, so it means those results can change without a code change. Results carry a format number, `SCHEMA` in `perf.rs` and in `perf_report.py`, and a test checks that the two match. Bump both when the results JSON changes shape. A pull request that changes the format, or that adds a scenario check `main`'s `perf` does not know, is not compared, and the full report says so.

   Nothing is committed. The nightly's `performance.json` is a history of `main` and is no longer what pull requests compare with; `main` records the second-fastest round of each timing (`load_ms`, `time_ms`, `realtime`, `rules_ms` and the language model's `median_ms` and `p90_ms`) and the median of everything else. Its `timings` field names that rule (round `rounds // 4 + 1`, fastest first); records from before the field existed used the median for timings too. Each platform also has `rounds` and `unsteady` (scenarios whose answers changed between rounds).

None of this fails a pull request over a slower number or a worse scenario. The comment reports them. On `main`, Measure and Performance report may fail without failing the release.

### Default models

`packages/core/defaults.json` holds the models the app starts with and the ones CI measures:

- `speech_model`: the one speech model dictation uses (Parakeet Unified, a streaming model), and the one Transcription measures. There is no setting for it.
- `cleanup_model`: the Ollama tag for cleanup, which Cleanup and Scenarios use.
- `teacher_speech_model`: the nightly review's speech model (Whisper large-v3). There is no setting for it either.
- `teacher_cleanup_model`: the nightly review's cleanup model.

Speech models are catalog ids (`packages/core/src/catalog.rs`), and CI downloads them through the catalog with its pinned checksum. For the cleanup model, `tools/performance/perf/run.sh` pulls the Ollama tag into its own Ollama, which checks the download against the registry's digests. Ollama tags can move, so the results record the digest of the weights that were pulled (`tools/performance/perf/fetch-ollama.py digest`). Changing a default changes the app and the next CI measurement together. The catalog test fails if a speech default is not in the catalog, which holds only these two speech models.

`release.yml` grants its `Tests` job `pull-requests: write` because Performance report asks for it, and a reusable workflow cannot ask for more than its caller. On pushes it does not comment.

Each scenario needs an `id`, a `kind`, the `raw` text and at least one check. `perf` refuses to run on an unknown key, a duplicate id, `items` without `list`, or an unknown category, so a misspelt check cannot pass silently. Scenario checks: `equals` (exact text), `contains` (each entry a phrase, or a list of alternatives), `absent` (phrases that must not remain, matched as whole words), `list` (`numbered`, `bullets` or `none`) with `items`, `paragraphs` (blocks separated by a blank line) and `min_lines`. `category` is `work` (the default, typing into Slack), `email`, `code` or `personal`. Some scenarios describe behaviour the app does not have yet, such as bullet points for items that are listed without being counted. They fail until it does, and the comment shows when that changes.

To run it locally (Linux or macOS):

```
npx moon run perf:measure          # tools/performance/perf/measure.sh: fetches, builds and writes .build/perf/local/head/1.json, 2.json, 3.json
python3 tools/performance/perf/perf_report.py .build/perf/local --head-sha local --out-json .build/perf/record.json --out-md .build/perf/comment.md
```

`tools/performance/perf/measure.sh` runs `fetch-test-fixtures.sh`, `tools/performance/perf/fetch-ollama.py .build/llm`, the release build, and `tools/performance/perf/run.sh`, which needs port 8089 free. To compare with another build, set `PERF_MAIN_BIN` to its `perf` binary and add `--main-sha <commit>` to the report; set `PERF_LLM_PORT` to use another. It never uses an Ollama you already run. Without `PERF_LLM_URL`, `target/release/perf tools/performance/perf/scenarios.json OUT.json` skips the cleanup model and runs everything else.

Run `npx moon run perf:test` for scenario validation and `npx moon run perf:test-report` for the report and the build comparison. CI runs the Rust tests on every platform and the Python tests on Linux when their tasks are affected.

## Things to know

- Passing here is not the same as working on a person's desktop. The automated tests have passed on Linux, and the Windows and macOS test jobs run in CI, but nobody has used the app by hand on Windows or macOS yet. See the status section of the [README](../README.md).
- On a machine with a live Wayland session, do not launch the app to test it. It takes keys and pastes into whatever is focused. Use the tests: the `os` and `desktop` tests start their own X server, sound server and session bus and never touch the desktop they run on.
- To check the formatter by hand without the app, the Style page has a "try it" box that runs `pipeline::compose` on text you type (command `try_format`).
