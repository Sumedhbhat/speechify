# Speechify

Hold Right Shift (or the key you pick) and speak, or double-tap it to dictate hands-free. A local streaming speech model transcribes while you talk, a small bar near the bottom of the screen shows the live text, and when you release the key the text is pasted into the focused app, with names and terms from your word list spelled your way. Optionally, a local language model (Ollama by default) polishes the text before it is pasted.

[docs/design.md](docs/design.md) explains how it is built.

## Install

Download the installer for your system from the [latest release](https://github.com/Sumedhbhat/speechify/releases/latest), or the newest nightly from the [releases page](https://github.com/Sumedhbhat/speechify/releases). [docs/releases.md](docs/releases.md) explains the channels.

## Run from source

You need Node 24 and Rust. On Linux, also install the WebKitGTK 4.1, appindicator and librsvg development packages.

```sh
npm ci
npm run tauri dev
```

On first start the app downloads Parakeet Unified 0.6B (731 MB, English) and checks its hash. Presses shorter than 300 ms are ignored.

## Check

```sh
npx playwright install --with-deps chromium   # once, for the window tests
npm run check     # typecheck every project
npm run lint      # oxlint and dprint
npm test          # dictation scenarios with the real model, and Playwright on the window
```

## Layout

An [Nx](https://nx.dev) workspace over npm workspaces.

| Project | Directory | What it is |
| --- | --- | --- |
| `@speechify/core` | `packages/core/` | The program: the dictation loop, the services it needs, and the messages between the window and the sidecar |
| `@speechify/transcribe-cpp` | `packages/transcribe-cpp/` | The speech model, through transcribe.cpp |
| `@speechify/os` | `packages/os/` | The desktop's keys, microphone, clipboard and model downloads |
| `@speechify/sidecar` | `apps/sidecar/` | The Node program that runs `core` and talks over stdin and stdout |
| `@speechify/desktop` | `apps/desktop/` | The Tauri window and tray, piping lines to the sidecar |
| `@speechify/ui` | `packages/ui/` | The window, in React |
| `@speechify/e2e` | `tests/e2e/` | Dictation scenarios with recorded clips, and the sidecar's protocol |
| `@speechify/ui-e2e` | `tests/ui/` | Playwright tests of the window |

## Known gaps

- **Wayland.** uiohook-napi uses X11. Under GNOME Wayland it needs `DISPLAY` (XWayland), and it only sees keys while an XWayland window has focus.
- **Clipboard on Linux.** This needs `wl-copy`/`wl-paste` or `xclip`. Only text is saved and restored.
- **Windows microphone.** There is no recorder for Windows yet.
