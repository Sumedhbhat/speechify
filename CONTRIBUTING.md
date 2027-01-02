# Contributing

This guide takes you from a fresh machine to a running copy of Speechify. [docs/design.md](docs/design.md) explains how the code is put together.

## 1. Install the tools

You need:

- **Rust**, through [rustup](https://rustup.rs). `rust-toolchain.toml` pins the exact version.
- **Node 24**, from [nodejs.org](https://nodejs.org) or a version manager. It runs moon, the task runner, and builds the window.
- **CMake and a C++ compiler**, because the speech library is built from source.
- On Linux and Windows, the **Vulkan headers and `glslc`**, because the speech library runs on the graphics card through Vulkan. macOS uses Metal and needs nothing extra.
- On an Intel or AMD processor, one with AVX2 (most since about 2013).

### Linux (Ubuntu 24.04 or newer)

Install these before the first build. Without the `-dev` packages the build stops with an error such as `The system library alsa required by crate alsa-sys was not found`.

```sh
sudo apt-get update
sudo apt-get install -y build-essential cmake curl git pkg-config \
  libasound2-dev libxkbcommon-dev \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
  libvulkan-dev glslc spirv-headers
```

Then install Node 24 from [nodejs.org](https://nodejs.org), and Rust:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Use an X11 session. On Wayland, the global key and pasting into other apps don't work: Speechify starts, but only hears the key while an X11 app has the focus.

### macOS

```sh
xcode-select --install
brew install cmake
```

Then install Rust and Node as above. The first time you dictate, macOS asks for **Microphone** and **Accessibility** access. When you run from source, grant them to the terminal you started it from, then start it again.

### Windows

- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with **Desktop development with C++**
- [CMake](https://cmake.org/download/), added to `PATH`
- The [Vulkan SDK](https://vulkan.lunarg.com/sdk/home#windows) (CI uses 1.4.363.1). Open a new terminal after installing it so that `VULKAN_SDK` is set.
- [rustup](https://rustup.rs) and [Node 24](https://nodejs.org)
- [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), which Windows 11 already has

## 2. Get the code and check your setup

```sh
git clone https://github.com/Sumedhbhat/speechify.git
cd speechify
rustup toolchain install
npm ci
cargo check --workspace --all-targets
```

The last command compiles everything, including the speech library, so the first run takes several minutes. If it ends with `Finished`, your setup is complete.

## 3. Run it

```sh
npx moon run speechify:dev
```

On first start the app downloads the speech model, Parakeet Unified 0.6B (731 MB, English), and checks its hash. When the window says it is ready, hold Right Shift and speak. A press shorter than 300 ms is ignored.

## 4. Check a change

```sh
npx playwright install --with-deps chromium   # once, for the window tests
npx moon run :lint :format :typecheck
npx moon run e2e:test ui-e2e:test
```

`e2e:test` holds a replayed key through eight recorded clips, feeds them to the real model and checks the live and pasted text against the human transcripts. It needs no microphone. `ui-e2e:test` builds the `harness` binary, then drives the window in Chromium against a headless copy of the app: its real commands and dictation loop, with the keyboard, microphone, clipboard, data folder and language model replaced by fixtures. Nothing touches your own settings, history or sound devices. Each window test loads the speech model, so the suite takes a few minutes.

CI also measures line coverage on Linux and fails below 85%. To see it locally, install the tool once, then run the tests inside its environment:

```sh
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov --version 0.9.4 --locked
eval "$(cargo llvm-cov show-env --sh)"
cargo llvm-cov clean --workspace
export SPEECHIFY_COVERAGE=1
npx moon run e2e:test ui-e2e:test
npx moon run harness:coverage
```

The Rust report is `coverage/rust.lcov`, and the window's is in `coverage/ui`.

To check that real key presses arrive, run this in a desktop session. It taps the real Right Shift and Right Ctrl keys. On macOS, allow Accessibility for the terminal first. On Linux it needs X11, or a virtual screen (`sudo apt-get install -y xvfb`, then put `xvfb-run -a` in front).

```sh
npx moon run e2e:keyboard
```

If you change a type the window receives from Rust, run `npx moon run speechify:bindings` and commit the result.

To compare the speed of your branch with another commit on your own machine, as CI does on every pull request, run this. It builds both, runs them in turns through the clips and writes `.build/perf/readings.jsonl`. It takes about ten minutes and needs room for two copies of the model in memory.

```sh
PERF_BASE=main npx moon run perf:measure
cargo run --release -p speechify-perf-report -- --column here=.build/perf/readings.jsonl \
  --base base --head head --title "This branch" --markdown /dev/stdout
```

### Checking the updater

`ui-e2e:test` includes `updates.spec.ts`, which drives Settings → Updates against a fake GitHub release feed in the harness. The real updater downloads a small test file and checks its signature against a throwaway test key in `tests/fixtures/updates.json`; installing is replaced by a fixture. It needs no signing key, no GitHub access, and installs nothing. Only try a real update from an installed copy on a machine you can throw away.

To publish a preview of a branch for others to try, push it and use **Actions → Release → Run workflow** on that branch. [docs/releases.md](docs/releases.md) covers publishing, signing and switching channels.

### Mutation testing

[cargo-mutants](https://mutants.rs) shows how much the tests in `tests/e2e` would notice if the code in `crates/core` were wrong. It makes one small change at a time, such as turning `<` into `<=` or deleting a function's body, then builds and runs the tests. A change that no test fails on is "missed" and points at behaviour nothing checks. It is a report, not a gate: CI runs it every Sunday in sixteen shards, on demand from the **Mutation testing** workflow, and on any push to a `mutants/` branch, and nothing fails when a mutant is missed. The summary lists the missed ones.

`.cargo/mutants.toml` holds the settings: mutate `crates/core`, run the tests in `speechify-e2e`, and build with the `mutants` profile, which skips link-time optimisation so each change rebuilds in minutes. The dictation tests use the speech model, so run `npx moon run e2e:test` once first to download it. Then commit or set aside your changes, because `--in-place` edits your files while it runs and puts them back afterwards:

```sh
cargo install cargo-mutants --version 27.1.0 --locked
cargo mutants --in-place --file 'crates/core/src/text/rules/*.rs'
```

Every mutant costs a build and a full test run, so pick files with `--file`, or only the lines your branch changed with `git diff main > branch.diff` and `--in-diff branch.diff`. The results are in `mutants.out`: `missed.txt` lists what the tests didn't notice.

cargo-mutants checks the untouched code first, but only with the tests of the package it mutates, and `speechify-core` has none. That is why the e2e tests must pass before you start, and why the test time limit is a fixed ten minutes rather than measured. A mutant that only makes the tests hang shows up as a timeout.

## 5. Build an installer

```sh
npx moon run speechify:build
```

The installers land in `target/release/bundle`. CI builds one for Linux, macOS and Windows on every pull request. [docs/releases.md](docs/releases.md) covers versions, signing and publishing.

A library the finished app loads on Linux must also be listed under `bundle.linux.deb.depends` in `apps/speechify/tauri.conf.json`. People who install the `.deb` don't have the `-dev` packages from step 1, so a missing entry only breaks on their machine.

## Optional: polishing with a language model

Polishing is off by default, and nothing else needs it. To try it, install [Ollama](https://ollama.com/download), download the default model, then turn polishing on in Settings:

```sh
ollama pull gemma3:4b
```

## Optional: the learning tools

`tools/learning` is a Python tool that learns from your own dictations: a table of corrections the app can apply, a subset of clips worth training on, and a LoRA for a speech model. [docs/learning.md](docs/learning.md) explains how it works. It needs [uv](https://docs.astral.sh/uv/getting-started/installation/), which fetches Python 3.12 and the pinned packages from `tools/learning/uv.lock` itself. Check it with:

```sh
npx moon run learning:check
```

Run it from `tools/learning`. Your data never goes into the repository: by default everything lands in `~/.cache/speechify-learning`.

```sh
cd tools/learning
uv run speechify-learn --device laptop export --library "<the app's data folder>"
uv run --extra train speechify-learn --device laptop teach
uv run speechify-learn --device laptop table --out "<the app's data folder>/learned"
```

Training a LoRA needs an NVIDIA GPU with 8 GB or more. On Windows, `uv sync --extra train` installs the CUDA build of PyTorch; elsewhere it installs the CPU build. The NeMo packages for Parakeet are not in the lock file. Install them as `docs/learning.md` describes.

## If something goes wrong

| What you see | What to do |
| --- | --- |
| `The system library … was not found`, or `Package … was not found in the pkg-config search path` | Install the Linux packages in step 1. |
| rust-analyzer: `Failed to run build scripts of some packages` | Run `cargo check --workspace --all-targets` to see the real error, which is usually a missing package from step 1. Fix it, then restart the language server. |
| rust-analyzer: `Failed to discover workspace` | It started before `Cargo.toml` was there, for example on another branch. Restart the language server. |
| `Could NOT find Vulkan` or `Could not find a package configuration file provided by "SPIRV-Headers"` | Install the Vulkan packages (Linux) or the Vulkan SDK (Windows) from step 1, then open a new terminal. |
| `cannot read the keyboard` | Use an X11 session on Linux. |
| `Speechify needs permission to hear its key` | Allow Accessibility on macOS, then start Speechify again. |

## Keep this guide true

A pull request that changes what someone has to install, or how they run or check the project, updates this file in the same pull request. Every Linux package that `.github/workflows/ci.yml` and `.github/workflows/release.yml` installs must be listed here too. CI installs from its own list, so it won't notice one missing from this guide.
