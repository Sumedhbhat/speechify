# Speechify layers

Each row shows what a project can depend on directly. Read from the importing project on the left to the dependency across the top. The matrix covers the eight current Moon projects.

| Importing project ↓ | `desktop` | `ui` | `application` | `os` | `core` | `bench` | `perf` | `e2e` |
| --- | :-: | :-: | :-: | :-: | :-: | :-: | :-: | :-: |
| `desktop` | Self | Build | Yes | Yes | Wiring | — | — | — |
| `ui` | — | Self | — | — | — | — | — | — |
| `application` | — | — | Self | — | Yes | — | — | — |
| `os` | — | — | — | Self | — | — | — | — |
| `core` | — | — | — | — | Self | — | — | — |
| `bench` | — | — | — | — | Yes | Self | — | — |
| `perf` | — | — | — | — | Yes | — | Self | — |
| `e2e` | Runs | Build | Yes | — | Yes | — | — | Self |

- **Yes** allows a direct code dependency.
- **Build** means `desktop` embeds the built `ui` assets. At runtime, the UI calls desktop commands through Tauri IPC.
- **Wiring** allows a direct dependency on `core`. In `desktop`, direct engine access belongs in `startup.rs`, `models.rs` and `platform.rs`.
- **Runs** means `e2e` builds the `desktop` binary with its `e2e` feature and drives it as a separate process. It never links to it.
- **Self** means imports within the same project follow that project's module conventions.
- **—** means a direct dependency between those projects is forbidden.

## What each layer owns

| Project | Directory | Moon layer | Role tag | Responsibility |
| --- | --- | --- | --- | --- |
| `desktop` | `desktop/` | Application | `layer/host` | Runs Tauri, handles commands, and connects the UI, application services and system adapters. |
| `ui` | `packages/ui/` | Library | `layer/presentation` | Renders the app and sends typed requests through Tauri IPC. |
| `application` | `packages/application/` | Library | `layer/application` | Coordinates dictation, history, settings and review. It reaches the operating system through its `Platform` trait, which the desktop provides. |
| `os` | `packages/os/` | Library | `layer/platform` | Provides microphone, keyboard, clipboard and window APIs. |
| `core` | `packages/core/` | Library | `layer/engine` | Recognizes and cleans up speech, and handles storage and learning. |
| `bench` | `tools/performance/bench/` | Tool | `layer/benchmark` | Evaluates the engine on recorded clips. |
| `perf` | `tools/performance/perf/` | Tool | `layer/performance` | Measures the engine's speed and checks for regressions. |
| `e2e` | `tests/e2e/` | Automation | `layer/e2e` | Seeds a scratch library with mock data, runs the real app and checks it through its interface. |

Moon checks project dependencies through the native layer and role rules in [`.moon/workspace.yml`](../.moon/workspace.yml). The `scope/*` tags group related projects. The wiring convention and the [UI module layout](architecture.md#the-interface) describe how to organize code within a project.
