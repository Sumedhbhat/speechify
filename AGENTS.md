# Working in this repository

Speechify is a [moon](https://moonrepo.dev) workspace over a Cargo workspace and one TypeScript project. Each directory with a `moon.yml` is one moon project, listed in `.moon/workspace.yml`. The executable is `desktop/`, the libraries it is built from are in `packages/`, the offline quality tools are in `tools/performance/`, and the end-to-end tests are in `tests/e2e/`:

| Project | Directory | What it is | Gate |
| --- | --- | --- | --- |
| `core` | `packages/core/` | The engine: recognition, cleanup prompt and vetting, formatting rules, storage, learning, default models (`packages/core/defaults.json`) | `lint`, `test`, `coverage` (report only during the rewrite; 100% of lines again before it merges) |
| `application` | `packages/application/` | What the app does for its user: dictation (shortcuts, the session, the controller), the nightly review, history, vocabulary, settings and models, behind the `Platform` and `Engines` contracts | `lint`, `test`, `coverage` (report only during the rewrite; 100% of lines again before it merges) |
| `os` | `packages/os/` | Microphone, key state, clipboard, focused window | `lint`, `test`, `coverage` (100% of lines but `src/capture/device.rs`) |
| `desktop` | `desktop/` | The Tauri app: window, tray, threads, commands, and the wiring that builds the real services | `lint`, `test`, `build`, `coverage` (at most the 53 listed uncovered lines) |
| `ui` | `packages/ui/` | The interface (Vite, Vitest) | `lint`, `test`, `build`, `coverage` (100%) |
| `perf` | `tools/performance/perf/` | The performance gate: model speed and cleanup scenarios | `lint`, `test`, `test-report`, `release`, `measure` |
| `bench` | `tools/performance/bench/` | Offline evaluation on recorded clips | `lint`, `test` |
| `e2e` | `tests/e2e/` | Playwright browser tests: the Speechify interface on isolated, seeded libraries, with step-by-step traces | `lint`, `test`, `run` |

`perf` and `bench` depend on `core` alone. Only `packages/core/`, `tools/performance/perf/`, the Rust toolchain, the native runtime pin, the performance report action and the CI setup can change what the performance gate measures, so CI runs it for nothing else. Keep it that way: model, prompt, formatting and pipeline code goes in `core`; anything about keys, sessions, windows or the interface goes in `application`, `os`, `desktop` or `ui`. If `core` needs something from those, the design is wrong.

Project edges are `dependsOn` in each `moon.yml`. Only the root `Cargo.toml` is tracked; it holds every external dependency version. Each crate's `Cargo.toml` is generated from `dependsOn` and `project.metadata.cargo` in its `moon.yml` by `npm ci` or `npm run sync:cargo`, so edit the `moon.yml`, never the generated file. `node tools/ci/check-graph.mjs` compares `cargo metadata` with Moon's edges, and CI fails if they drift. See [Cargo manifests](docs/architecture.md#cargo-manifests).

Moon enforces project dependencies using the layer and tag constraints in `.moon/workspace.yml`. `desktop` uses `application`, `os`, `ui` and `core`. `application` uses `core` only and reaches the OS through its `Platform` trait. `ui`, `os` and `core` use nothing in the workspace. `bench` and `perf` use `core` only. `e2e` serves `ui` in Chromium and uses `application` and `core` for its test backend. Within projects, keep desktop's direct engine access in `startup.rs`, `models.rs` and `platform.rs`. Use cases go in `application`, and a Tauri command calls one of its operations. In `packages/ui/src`, imports go from the shell to `pages/`, then to `features/<name>/` and `shared/`. See [Architecture layers](docs/architecture.md#layers).

Rust tests never sit in source files. `core`'s are behaviour tests in `packages/core/tests/behaviour/`, mirroring `src/` and using only the public API (plus the internals marked `visibility::make`); `os` and `desktop` have only integration tests in `tests/*.rs`, which can reach nothing but their public seams; the other crates' are still in `tests/unit/`, mirroring `src/`, until their layer is rewritten. See [Where tests live](docs/testing.md#where-tests-live). The `tests-in-src` ast-grep rule (`tools/lint/rules/`), run by every Rust project's `lint` task, enforces it.

Before you finish a change, see what it reaches and run that:

```
npx moon query affected --downstream deep            # uncommitted changes
npx moon query affected origin/main:HEAD --downstream deep  # the whole branch, as CI sees it
npx moon run :lint :test :build --affected --downstream deep
```

`measure` needs the default models and a language model server. Leave it to CI unless you are changing `tools/performance/perf/`. Run `e2e:run` for browser-facing changes. Use `npm run e2e:ui` to choose scenarios and inspect their traces. See [End-to-end tests](docs/testing.md#end-to-end-tests).

More: [docs/architecture.md](docs/architecture.md) (projects, edges, modules), [docs/testing.md](docs/testing.md) (tests, coverage, CI, the performance gate), [docs/building.md](docs/building.md).
