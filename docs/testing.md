# Testing

## Commands

```
bash scripts/fetch-test-fixtures.sh   # speech runtime + two test models (46 MB and 90 MB), writes .build/test-env.sh
source .build/test-env.sh
cargo test --workspace --locked       # Rust tests
npm test                              # interface tests (Vitest, jsdom)
bash scripts/coverage.sh              # the coverage gate: core, application and ui
bash scripts/coverage.sh application  # one part of it
npx moon run :lint :test :build --affected --downstream deep   # only what your uncommitted changes reach
npm run e2e                           # the real app on seeded data, driven through its interface (see End-to-end tests)
```

On Windows run the script under Git Bash and pass `python`: `bash scripts/fetch-test-fixtures.sh python`.

`fetch-test-fixtures.sh` runs `fetch-native.py`, then downloads two models pinned by revision and SHA-256 and cached in `.build/models`: Whisper tiny.en (Q8_0, 46 MB) and Parakeet TDT/CTC 110M (Q4_K_M, 90 MB, the only small model that reports per-word confidence). It writes `.build/test-env.sh`, which sets `SPEECHIFY_NATIVE_DIR`, `SPEECHIFY_TEST_MODEL` and `SPEECHIFY_TEST_TOKEN_MODEL`. Rerunning it is cheap: files that match their checksums are not downloaded again.

The speech-engine tests in `packages/core/tests/unit/native.rs` (for `packages/core/src/native.rs`) run against the real runtime and those models, using `packages/core/tests/fixtures/jfk.wav`. Without the variables they skip, unless `SPEECHIFY_REQUIRE_NATIVE=1` is set, in which case they fail. CI and `coverage.sh` set it, so a missing runtime cannot pass quietly.

Useful narrower runs:

```
cargo test -p speechify-core format        # the formatter
cargo test -p speechify-application session
npx vitest run --root ui tests/format.test.ts
npx vitest                                 # watch mode
```

## Where tests live

Tests never sit in source files. A crate's Rust tests are in its `tests/unit/` folder, which mirrors `src/`: the tests for `packages/core/src/format/numbers.rs` are in `packages/core/tests/unit/format/numbers.rs`, and a binary's `main.rs` tests are named after the crate (`tools/performance/perf/tests/unit/perf.rs`). The source file ends with the only line that points at them:

```rust
#[cfg(test)]
#[path = "../../tests/unit/format/numbers.rs"]
mod tests;
```

That keeps each test file a child module of the code it tests, so it can reach private functions without making them public, and test builds compile it while normal builds never see it. Cargo treats only files directly in `tests/` as integration tests, so `tests/unit/` is not built on its own. Test-only helpers shared by several test files go in a test file too, as `pub(crate)` items (for example `Talker` in `packages/core/tests/unit/asr.rs`), or in `packages/core/src/testing.rs` when `application`'s tests need them. The interface's tests are in `packages/ui/tests/`.

`node tools/ci/check-tests.mjs` fails if anything compiled only for tests appears under a `src/` folder: `#[test]` and `#[tokio::test]` (with or without arguments), inner attributes such as `#![cfg(test)]`, and any `cfg` or `cfg_attr` whose condition needs `test`, such as `cfg(test)` or `cfg(all(test, unix))`, other than the three-line stub. Code under `cfg(any(test, feature = "fakes"))` is allowed, because the `fakes` feature also builds it: those are the doubles `application`'s tests import from `core`. CI runs the check on Linux with the lint step.

## What is tested, and how

- **`packages/core/`**: unit tests in `packages/core/tests/unit/`, one file per module. The formatter passes are tables of input and output pairs. The HTTP client, the model download and the Ollama calls run against a small local test server (`packages/core/src/testing.rs`). The SQLite store runs in memory.
- **`packages/application/`**: `session.rs` drives the state machine with explicit timestamps, so hold, tap, double-tap and the 20-minute limit are tested without sleeping. `app.rs` runs whole dictations through a fake `Platform` and the fake engines that `core` exports behind its `fakes` feature. The interface's operations (`library.rs`, `history.rs`, `review.rs`, `models.rs`, `preview.rs`) run against a database in a scratch folder, and the language model server and download progress against `core`'s local test server and a fake fetch.
- **`packages/ui/`**: Vitest with jsdom. `packages/ui/tests/fakes.ts` provides a fake `api` and fake events, so each page and the bar are tested as DOM without Tauri.
- **`packages/os/` and `desktop/`**: compiled and linted, and not unit tested. They drive real devices and windows. Their logic is kept small on purpose. Only pure helpers (such as the key-name mapping in `packages/os/src/keys.rs`) have tests. The end-to-end tests run the `desktop` binary with its commands, windows and database.
- **`tests/e2e/`**: the real app on mock data, driven through its interface. See [End-to-end tests](#end-to-end-tests).

## The coverage gate

`bash scripts/coverage.sh` requires:

| Part | Measured by | Requirement |
| --- | --- | --- |
| `packages/core/` | `cargo llvm-cov` | Every line run by a test. The script parses the LCOV file and fails listing any line with zero hits |
| `packages/application/` | `cargo llvm-cov` | The same, counting only `packages/application/` lines |
| `packages/ui/src/` (TypeScript) | Vitest with V8 coverage | 100% of lines, functions, branches and statements (`packages/ui/vitest.config.ts`). `main.ts`, `bar.ts`, `shared/api.ts` and `env.d.ts` are excluded: they only wire real dependencies |
| `packages/os/`, `desktop/` | not measured | compiled and linted only |

`packages/core/src/testing.rs` is excluded from the Rust measurement. Reports are written to `coverage/`.

You need `cargo-llvm-cov` 0.9.1 (`cargo install cargo-llvm-cov --version 0.9.1 --locked`) and the `llvm-tools-preview` component, which `rust-toolchain.toml` already lists.

A habit the code follows: a line that can only run when a test is about to fail (a `panic!` in a test helper) is written on one line with `#[rustfmt::skip]` so it is not counted as unexecuted code. See `text()` in `packages/core/tests/unit/pipeline.rs`.

## CI

`.github/workflows/ci.yml` runs on pull requests and is reused by the release workflow on pushes.

moon decides what each run checks. The first step of every Test job, `tools/ci/plan.mjs`, runs `moon query affected <base>:HEAD --downstream deep` to find which tasks the pull request reaches, and writes the list and the reason for each task to the job summary. Every later step runs only those tasks, with `npx moon run`. Pushes to `main` and release branches run every task. A pull request that only edits `docs/` or top-level Markdown runs none; one that changes `.moon/`, `tools/ci/` or `ci.yml` runs all of them. See [architecture.md](architecture.md#projects-and-their-gates) for which change reaches which task.

- **Test (ubuntu-24.04, macos-15, windows-2025)** plans with Moon, which enforces layers and tags when it builds the project graph. It fetches the runtime and test models only if `core:test` will run, then runs the affected `test` and `build` tasks. On Linux, `tools/ci/check-graph.mjs` verifies that Moon's `dependsOn` entries match the local Cargo dependencies in the crate manifests that `npm ci` generated. Linux also runs the affected `lint` and `test-report` tasks, including Rust formatting and Clippy, Prettier, and the report's Python tests. A pull request that only edits `docs/` passes without building anything.
- **Tauri full coverage gate**: runs only after every Test job passed, then runs the affected `coverage` tasks (`scripts/coverage.sh core`, `application`, and the `ui` Vitest run) and uploads `coverage/` for 14 days.

When `e2e:run` is affected, each Test job then builds the app with its `e2e` feature, runs the end-to-end tests and uploads their replay as the `e2e-replay-<platform>-<attempt>` artifact, whether they pass or fail. On Linux they run under Xvfb.

These three job names are required checks, so they always run; a job with nothing to do passes.

On a pull request, each Test job first checks that the branch contains the latest commit of its base branch, and fails with "This branch is behind main" if not. Rebase onto the latest base and push again. The `main` ruleset also requires a branch to be up to date before it merges, so a branch that falls behind after its checks passed has to be rebased again too. Stacked pull requests are checked against the branch they are based on, and their performance comment compares with that branch's tip and names it.

A new pull request run cancels the one it supersedes. Release runs always finish.

## End-to-end tests

`tests/e2e/` starts the real Speechify binary, with its Rust backend, its built interface and its SQLite database, on a library seeded with mock data. WebdriverIO then uses the app the way a person would: it opens pages, types, clicks, restarts the app and checks what is on screen. One spec file gets one app and one fresh library.

```
npm run e2e                                                              # build the app and the seeder, then run every spec
npx wdio run tests/e2e/wdio.conf.ts --spec tests/e2e/specs/learning.e2e.ts   # one spec, once they are built
E2E_SLOW_MS=800 npx wdio run tests/e2e/wdio.conf.ts                      # wait 0.8 s after each step, to watch it live
```

`npm run e2e` is `npx moon run e2e:run`. Running `wdio` directly skips the build, so rerun `npm run e2e` after changing Rust or interface code. Set `CARGO_TARGET_DIR` if your builds go somewhere other than `target/`.

On a desktop the app's window opens and you can watch the run. On Linux without a display, WebdriverIO starts Xvfb (`xvfb-run` must be installed). Linux needs the same WebKitGTK packages as any build.

### The replay

Every run writes `.build/e2e/replay/index.html`. Open it in a browser. It lists every test, and any failed hook, and for each one every click, every typed text and every assertion, with a screenshot of the app taken after that step. Play steps through them like a video. The arrow keys move one step. A failed test opens on the step that failed, with the error above it and a link to the app log when one exists. In CI, download the `e2e-replay-<platform>-<attempt>` artifact, unzip it and open `replay/index.html`.

### How it works

- `cargo build -p speechify --features e2e --profile e2e` builds a test app. It embeds the built interface, as a release does, and serves WebDriver from inside the app ([`tauri-plugin-wdio-webdriver`](https://crates.io/crates/tauri-plugin-wdio-webdriver)) on `127.0.0.1`, on the port in `TAURI_WEBDRIVER_PORT`. It keeps its database and log in `SPEECHIFY_E2E_DATA_DIR` and refuses to start without it. Its identifier is `org.sumedhbhat.speechify.e2e` (set by `desktop/build.rs`), so any folder Tauri derives is never an installed Speechify's, and its windows are incognito with their WebView data folder inside the run's folder, so WebView2, WebKitGTK and WKWebView keep nothing elsewhere. It does not take the single-instance lock, does not read the keyboard (so your shortcuts never reach it), and does not change launch at login. `speechify --version` ends in `(e2e)`. The Cargo profile puts it in `target/e2e/speechify`, so normal builds and end-to-end tests have separate executables. Before the first spec the runner checks a copy's version and puts it in `.build/e2e/bin/` only if it says `(e2e)`. If that check fails, the replay shows the error. Builds without the feature contain none of this.
- Before each spec, `seed` (`tests/e2e/src/main.rs`) writes `tests/e2e/fixtures/library.json` into `.build/e2e/runs/<spec>/data` through the app's own storage code. The app starts with its config, cache and WebView folders under that run's folder too, so it never touches an installed Speechify. `browser.restartApp()` restarts it on the same data, to check what survives a restart. If the app fails to start, or starts but WebDriver cannot open a session, the runner stops it and the replay shows a failed "Start Speechify" step with the reason.
- In the fixture, `settings` and each dictation overlay the app's own defaults, so they list only what matters. A field the app does not store is an error, not silently dropped. Each dictation needs `minutes_ago`. `cargo test -p speechify-e2e` (`tests/e2e/tests/unit/seed.rs`) seeds the fixture into a scratch folder, so a change to the storage types that breaks the fixture fails without starting the app.
- Specs are `tests/e2e/specs/*.e2e.ts`. `tests/e2e/support/ui.ts` has the shared steps: `openPage`, `field` (a control by its label), `entry` (a History row by its text), `typeInto` and `tryFormat` (the Style page's live formatter). `browser.restartApp()` and `browser.choose(label, value)` are commands, so they appear by name in the replay.

What they do not cover: dictation itself (the microphone, global shortcuts, models and pasting into other apps), which `packages/application/tests/unit/app.rs` tests through fakes. The WebDriver server clicks through JavaScript, which does not pick an option in a `<select>`, so `browser.choose` sets the value and sends the `change` event a person's pick would.

## Performance and cleanup scenarios

On pull requests and on pushes to `main`, `ci.yml` measures performance when the planner selects `perf:measure`. Changes to `packages/core/`, `tools/performance/perf/`, the toolchain, the speech runtime pin, the report action, or the CI and Moon setup reach the gate. For a root `Cargo.toml` edit that only changes pins unused by `perf` and `core`, such as `enigo` or `tauri`, the planner skips measurement if any accompanying `Cargo.lock` changes leave the measured dependency graph intact. See [Projects and their gates](architecture.md#projects-and-their-gates).

A change limited to the interface, desktop shell, `packages/application/`, `packages/os/`, `tools/performance/bench/`, docs, or `Cargo.lock` skips measurement. On `main` the comparison is with the commit the newest nightly's `performance.json` was measured at, so a cancelled or failed measurement is made up on the next merge. If that file or commit can't be found, the gate runs. Release branches skip measurement. The Test job's summary says why. When the gate is skipped, the nightly release reuses the previous `performance.json`, which still names the commit it was measured at.

The jobs run in this order:

1. **Test (ubuntu-24.04, macos-15, windows-2025)** also builds the `perf` binary (`tools/performance/perf/src/main.rs`, `moon run perf:release`) in release mode. On a pull request it builds `perf` a second time from the commit on `main` that the pull request is merged onto (the first parent of GitHub's merge commit), in a git worktree with the same target folder (if that commit has `tools/ci/cargo-manifests.mjs`, it generates that commit's manifests first, using this checkout's moon, wherever its crates are; an older commit that tracks its manifests builds as it is), and caches that build by commit and platform. If that build fails, the Test job still passes, the comment names no commit of `main`, and the full report says `main` was not compared. Both binaries are uploaded. It then compares the two binaries with `tools/ci/same-build.py`, byte for byte except for the two macOS fields below. On Windows both are linked with `/Brepro`, which replaces the link time and the debug signature MSVC writes into every `.exe` with a hash of its contents; without it no two Windows builds ever match. On macOS the comparison leaves out the `LC_UUID` and the code signature: the linker derives the UUID from temporary object paths before `strip`, and the ad-hoc signature hashes the page that holds it, so those 48 bytes differ between two builds of the same code while everything the program runs is compared. The signature must sit where the linker puts it, at the end of the file and after the load commands and the contents of every segment but `__LINKEDIT`, and both builds must pass `codesign --verify --strict`; otherwise they are compared byte for byte, or count as different. When every changed file that reaches the gate is code built into `perf` (listed in `tools/ci/compiled.mjs`: the sources and tests of `packages/core/` and `tools/performance/perf/`, `packages/core/defaults.json`, both `moon.yml` files, the root `Cargo.toml` and `Cargo.lock`, `rust-toolchain.toml`), and the two builds are the same, that platform is not measured: the same program performs the same, and measuring it would only show the runner's noise. Other changed files inside a Moon project, and Markdown anywhere, count only if Moon says they affect the gate (`perf:release` or `perf:measure`); any other file outside the projects, such as `.gitattributes`, means the platform is measured. A change to `packages/core/`'s tests alone builds to the same `perf`; most source edits, even a comment that moves the lines below it, do not, and are measured. A change to anything `perf` reads while it runs (`scenarios.json`, `run.sh`, the Ollama or speech runtime pin, the report, the CI setup) is measured, but on a platform where the two builds are the same only the pull request's build runs: `main`'s would run the same program on the same inputs, so the report compares that platform with itself and every difference is zero by construction. The Test job marks this with an empty `.build/perf-bin/same` in the uploaded binaries. Both builds would run with the pull request's speech runtime, models, Ollama and scenarios, so a change to one of those cannot show as a difference anyway.
2. **Measure (linux, macos, windows)** starts as soon as the Test job of its own platform passes, unless that platform was left unmeasured as the same build, without waiting for the other platforms. On macOS it first turns Spotlight indexing off (`mdutil -a -i off`): sampled during a run, Spotlight's `mds_stores` and `mdworker_shared` took the CPU whenever `perf` started and wrote files, and one transcription took 17.6 s instead of 0.8 s; with it off, the slowest round of either build stayed under 1.8 s. Each platform is its own pair of jobs (`test-linux` then `measure-linux`, and so on) rather than one matrix, because a matrix job waits for every entry of the matrix before the next job starts. The pairs share their steps through YAML anchors. Each Measure job takes the binaries built on its own platform and runs `tools/performance/perf/run.sh`. It starts one Ollama and runs the pull request's build once to warm up, discarding the result, so neither build pays for the cold start. Then it runs the pull request's build and `main`'s build in turns, 5 rounds each (`PERF_ROUNDS`): main then branch, branch then main, and so on. It then asks `perf_report.py --needs-confirmation` whether any number differs beyond the rule below; if one does, it measures 5 more rounds of each into `confirm/`, starting with the other build so neither always goes first, and a change is reported only if those rounds show it too, in the same direction. Both get the pull request's `scenarios.json`. Each run measures three things:
   - **Transcription**: speech to raw text on `jfk.wav` with the default speech model. It reports the load time, the median time to text over 3 warm runs, the speed relative to real time, and the share of words wrong.
   - **Cleanup**: raw text to the typed text. It reports the rule formatter's time over every scenario, and the language model's typical and slowest call times. It also counts how many of the model's answers the app rejected, using the rules instead.
   - **Scenarios**: each case in `tools/performance/perf/scenarios.json` runs through the rules alone and through the default language model, with the real system prompt (`packages/core/src/prompts/cleanup.txt`), vetting and fallback. Results are grouped by `kind`: corrections, repetition, lists, paragraphs, fillers, formatting, and keep as said.

   The language model runs under Ollama `v0.40.19`, which `tools/performance/perf/fetch-ollama.py` pins by SHA-256, and is called through Ollama's own `/api/chat` with thinking off, the way the app calls it by default. `tools/performance/perf/run.sh` starts an Ollama of its own on port 8089 (`PERF_LLM_PORT`) with its models in `.build/llm/models`, one request at a time and a 4096-token context. The model runs on the CPU on every platform, as the gate always has: on Linux and Windows the fetch keeps only Ollama's CPU libraries, leaving out the CUDA and Vulkan ones, and after the pull `tools/performance/perf/run.sh` re-creates the tag through `/api/create` with `num_gpu` 0, the same name and weights with no layers on a GPU. Ollama has no server-wide switch for this, and a runner's virtual GPU can be several times slower than its CPU, which would make the numbers jump between runs. The digest is read before the re-create. CI uploads the server log on every run, so it shows which backend ran. CI gives each request 180 seconds instead of the app's 6, and sends short dictations to the model too, so the prompt is judged on its answers rather than on how fast the runner is.
3. **Performance report** waits for every Measure job, uses results only from those that succeeded in this attempt (so a rerun never reports an earlier attempt's artifact), and runs `.github/actions/performance-report` with one input, `target`:
   - `branch` (pull requests): compares the pull request with `main` measured in the same Measure jobs and adds a new comment to the pull request on every run, headed with the commit it measured and the commit of `main` it was compared with, so the comments read as a timeline of what each push changed. The comment is one table, `tools/performance/perf/perf_comment.md`: a column per platform, a row per timing and count, then a row per scenario group with the rules and the language model's passes. A platform whose `perf` build is the same as `main`'s is headed "same build as `main`" and shows only this branch's values. When no platform was measured because every build was the same as `main`'s, it says so in one line instead, using `tools/performance/perf/perf_comment_unchanged.md`. Everything else goes in the run's job summary, which the comment links as its full report, laid out by `tools/performance/perf/perf_summary.md`; `perf_report.py` fills in the `$name` fields of these templates, so a wording or order change goes in a template, not the script.
   - `main` (pushes to `main`): saves the three platforms as the `performance-baseline` artifact, only when all three were measured. `release.yml` attaches it to the nightly release as `performance.json`. When there is none, because the gate was skipped or a platform was missing, `release.yml` copies `performance.json` from the newest earlier nightly that has one.

   The comment's table and the full report:
   - compare every number with `main` from the same job and runner. Timings use each side's second-fastest round, because a busy runner only ever adds time: on unchanged macOS code with Spotlight off, medians differed by up to 30% while the second-fastest rounds of time to text, the rules and the language model agreed within 8% (loading the model, which depends on what is already in the file cache, still differed by 31%). The second-fastest rather than the fastest, so that one unusually quick round cannot set the result; with 3 rounds it is the fastest. Counts and error rates use the median. The medians are not used for timings: a runner only ever adds time, so a build that ran fast in two rounds can run that fast, and judging by the median let three slowed rounds report a regression that was not in the code. It marks a change only when it is beyond ±10%, beyond a small absolute floor, and beyond twice the spread of each build's own 3 fastest rounds (a real change moves every round and leaves that spread alone; a noisy runner widens it), and when the rounds of the two builds separate: for timings, the 3 fastest rounds of one build all beat the 3 fastest of the other, because a slow round is the runner, and requiring every round to separate let one slow round of `main` hide a real 50% slowdown. On macOS, loading the speech model, which depends on the file cache and ranged from 200 to 1,590 ms within one job, must separate in every round, as must counts and error rates everywhere. A timing change is measured as the larger value over the smaller, for the ±10% margin and against the spread alike, so time to text and speed agree unless one of them misses its small absolute floor. Every change must then show again in the 5 confirming rounds. Resampling the rounds of 14 real Measure jobs in which both builds were the same program: the old rule (every round separated, one set, `~` for the rest) marked a false difference in 1.8% of macOS runs and showed `~` in 83%; this rule marks nothing on Linux and Windows and something in 0.1% of macOS runs. In the same data a real 30% slowdown of time to text is caught in 100% of Linux runs and 95% of Windows runs; macOS runners are noisy enough within one job that it is caught in about one run in five, while a 2× slowdown is marked on at least one row in 97% of macOS runs and 3× in all of them, never in the wrong direction. Each timing cell also shows that build's spread, the slowest of its 3 fastest rounds over the fastest, for the branch and for `main`, so the reader can see how much noise the change had to beat. A cell whose change is not confirmed shows only the values and spreads, with no percentage and no ~, because under the old rule most macOS comments showed a difference that was not there;
   - count a scenario as having started or stopped passing only when it passed in every round of one build and failed in every round of the other, so a language model answer that wobbles between rounds is not a change.

   The full report also lists those scenarios, shows every failing scenario with what was said and what came out, names any platform without results, and ends with a JSON summary for tools to read, keyed by stable metric names such as `time_ms` and `llm_p90_ms`.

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

Run `npx moon run perf:test` for scenario validation and `npx moon run perf:test-report` for the report and the planner's Cargo input comparisons. CI runs the Rust tests on every platform and the Python tests on Linux when their tasks are affected.

## Things to know

- Passing here is not the same as working on a person's desktop. The automated tests have passed on Linux, and the Windows and macOS test jobs run in CI, but nobody has used the app by hand on Windows or macOS yet. See the status section of the [README](../README.md).
- On a machine with a live Wayland session, do not launch the app to test it. It takes keys and pastes into whatever is focused. Use the tests.
- To check the formatter by hand without the app, the Style page has a "try it" box that runs `pipeline::compose` on text you type (command `try_format`).
