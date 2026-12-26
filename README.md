# Speechify

Hold Right Shift (or the key you pick) and speak, or double-tap it to dictate hands-free. A local streaming speech model writes the text while you talk, a small bar near the bottom of the screen shows it, and when you let go it is pasted into the app you are in, with names and terms from your word list spelled your way. Optionally, a local language model (Ollama by default) polishes the text before it is pasted.

[docs/design.md](docs/design.md) explains how it is built.

## Install

Download the installer for your system from the [latest release](https://github.com/Sumedhbhat/speechify/releases/latest), or a nightly or branch preview from the [releases page](https://github.com/Sumedhbhat/speechify/releases). Once installed, Settings → Updates moves between Stable, Nightly and Preview. [docs/releases.md](docs/releases.md) explains the channels.

On Linux, install the `.deb` with `sudo apt install ./Speechify-<version>-linux-amd64.deb`, so `apt` also installs the libraries it needs.

## Run it from source

[CONTRIBUTING.md](CONTRIBUTING.md) is the setup guide: what to install on Linux, macOS and Windows, how to run Speechify, and how to check a change.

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
- The speech model runs on the graphics card through Vulkan (Linux, Windows) or Metal (Mac), and on the CPU when there is none. CUDA is not built in.
- The microphone opens only when you press the key, so the very start of a word can be clipped.
- Only text on the clipboard is restored after a paste.
