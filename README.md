# Speechify

Hold Right Shift (or the key you pick) and speak, or double-tap it to dictate hands-free. A local streaming speech model writes the text while you talk, a small bar near the bottom of the screen shows it, and when you let go it is pasted into the app you are in, with names and terms from your word list spelled your way. Optionally, a local language model (Ollama by default) polishes the text before it is pasted.

[docs/design.md](docs/design.md) explains how it is built.

## Install

Download the installer for your system from the [latest release](https://github.com/Sumedhbhat/speechify/releases/latest), or the newest nightly from the [releases page](https://github.com/Sumedhbhat/speechify/releases). [docs/releases.md](docs/releases.md) explains the channels.

## Run it from source

You need Rust, Node, CMake and a C++ compiler. The speech library, [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), is built from source on the first build. On Linux, also install the ALSA, X11, Xtst, Xi, xkbcommon, WebKitGTK 4.1, appindicator and librsvg development packages.

```
npm ci
npx moon run speechify:dev
```

On first start the app downloads Parakeet Unified 0.6B (731 MB, English) and checks its hash. A press shorter than 300 ms is ignored.

## Check it

```
npx moon run :lint :format :typecheck
npx moon run e2e:test ui-e2e:test
```

`e2e:test` holds a replayed key through eight recorded clips, feeds them to the real model and checks the live and pasted text against the human transcripts. `ui-e2e:test` drives the window in Chromium with a fake of Tauri's IPC.

## Layout

A [moon](https://moonrepo.dev) workspace over a Cargo workspace:

| Project     | Directory         | What it is                                                                                     |
| ----------- | ----------------- | ---------------------------------------------------------------------------------------------- |
| `core`      | `crates/core/`    | The program: the recognizer and the dictation loop, plus the traits it needs from the computer |
| `os`        | `crates/os/`      | The desktop's keys, microphone, clipboard and terminal                                         |
| `speechify` | `apps/speechify/` | Starts `core` with the desktop                                                                 |
| `e2e`       | `tests/e2e/`      | The scenario test with recorded clips                                                          |

## Known gaps

- Wayland: global keys and pasting into other apps don't work. Use an X11 session, Windows or macOS.
- The speech model runs on the CPU, or on Metal on a Mac.
- The microphone opens only when you press the key, so the very start of a word can be clipped.
- Only text on the clipboard is restored after a paste.
