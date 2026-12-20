# Speechify

Hold Right Shift and speak. A local streaming speech model transcribes while you talk, and the live text appears on one line in the terminal. Release the key and the text is pasted into the focused app.

For now it is a background program started from a terminal. [docs/design.md](docs/design.md) explains how it is built.

## Run

You need Bun 1.4.5 to install packages, Node 24 to run the program, and a streaming transcribe.cpp model, for example Parakeet Unified (`parakeet-unified-en-0.6b-Q8_0.gguf`).

```sh
bun install
bun start path/to/model.gguf     # or: SPEECHIFY_MODEL=path/to/model.gguf bun start
```

Presses shorter than 300 ms are ignored. Ctrl+C quits.

## Check

```sh
bun run check     # typecheck every project
bun run fmt:check # oxfmt; bun run fmt rewrites files
bun run lint      # oxlint
bun run test      # downloads the test model once, then plays recorded speech through the program
```

The test holds a replayed key through eight recorded clips, feeds them to the real model, and checks the live text and the pasted text against the human transcripts.

## Layout

An [Nx](https://nx.dev) workspace over Bun workspaces.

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
