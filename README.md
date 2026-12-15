# Speechify

Hold Right Shift and speak. A local streaming speech model writes the text while you talk, and when you let go it is pasted into the app you are in.

For now it is a background program started from a terminal. [docs/design.md](docs/design.md) explains how it is built.

## Run it

You need Rust, Node (for moon), CMake and a C++ compiler. The speech library, [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), is built from source on the first build. On Linux, also install the ALSA, X11, Xtst, Xi and xkbcommon development packages.

```
npm ci
npx moon run e2e:model
npx moon run speechify:run -- .build/models/parakeet-unified-en-0.6b-Q8_0.gguf
```

`e2e:model` downloads Parakeet Unified 0.6B (731 MB, English) and checks its hash. `SPEECHIFY_MODEL` works instead of the argument. The terminal shows the words as they are recognised: settled text in full, the still-changing tail dimmed. A press shorter than 300 ms is ignored.

## Check it

```
npx moon run :lint :test
```

`lint` runs rustfmt and clippy on every project. The only test, `e2e:test`, holds a replayed key through eight recorded clips, feeds them to the real model and checks the pasted text against the human transcripts.

## Layout

A [moon](https://moonrepo.dev) workspace over a Cargo workspace:

| Project | Directory | What it is |
| --- | --- | --- |
| `core` | `packages/core/` | The program: the recognizer and the dictation loop, plus the traits it needs from the computer |
| `os` | `packages/os/` | The desktop's keys, microphone, clipboard and terminal |
| `speechify` | `apps/speechify/` | Starts `core` with the desktop |
| `e2e` | `tests/e2e/` | The scenario test with recorded clips |

## Known gaps

- Wayland: global keys and pasting into other apps don't work. Use an X11 session, Windows or macOS.
- The speech model runs on the CPU, or on Metal on a Mac.
- The microphone opens only when you press the key, so the very start of a word can be clipped.
- Only text on the clipboard is restored after a paste.
