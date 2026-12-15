# Speechify

Hold Right Shift and speak. A local streaming speech model transcribes while you talk, and the live text appears on one line in the terminal. Release the key and the text is pasted into the focused app.

[docs/design.md](docs/design.md) explains how it is built.

## Run

You need Node 24 and Rust. On Linux, also install the WebKitGTK 4.1, appindicator and librsvg development packages.

```sh
npm ci
npm run tauri dev
```

On first start the app downloads Parakeet Unified 0.6B (731 MB, English) and checks its hash. Presses shorter than 300 ms are ignored.

## Check

```sh
npm run check     # typecheck every project
npm run lint      # oxlint and dprint
npm test          # dictation scenarios with the real model, and Playwright on the window
```

## Layout

An [Nx](https://nx.dev) workspace over npm workspaces.

| Project           | Directory         | What it is                                                                                       |
| ----------------- | ----------------- | ------------------------------------------------------------------------------------------------ |
| `@speechify/core` | `packages/core/`  | The program: the recognizer and the dictation loop, plus the services it needs from the computer |
| `@speechify/os`   | `packages/os/`    | The desktop's keys, microphone, clipboard and terminal                                           |
| `@speechify/app`  | `apps/speechify/` | Starts `core` with the desktop layers                                                            |
| `@speechify/e2e`  | `tests/e2e/`      | The scenario test with recorded clips                                                            |

## Known gaps

- **Wayland.** uiohook-napi uses X11. Under GNOME Wayland it needs `DISPLAY` (XWayland), and it only sees keys while an XWayland window has focus.
- **Clipboard on Linux.** This needs `wl-copy`/`wl-paste` or `xclip`. Only text is saved and restored.
- **Windows microphone.** There is no recorder for Windows yet.
