# Design: the Effect version

This document describes how Speechify is put together and why. Every feature pull request updates it, so it always describes the current code.

## What exists

Hold Right Shift and speak. While the key is held, the microphone feeds a streaming speech model, and the words appear in the terminal as they are recognised. When you let go, the final text is pasted into the app you are in. Presses shorter than 300 ms are ignored.

## Principles

- **Streaming only.** Audio goes into the model while you are still speaking. There is no record-then-transcribe path.
- **The logic lives in `core`.** The program does nothing but provide layers and run `core`. Anything that touches the computer is an Effect service that `core` declares and `os` implements.
- **End-to-end tests only.** One scenario test plays recorded speech through the real `run` program and the real model. There are no per-function tests.
- **Dependencies are pinned exactly**, and only to releases at least 14 days old.

## Layers

```
apps/speechify  ──▶  core  ◀──  os
                      ▲
tests/e2e  ───────────┘
```

| Project | Role |
| --- | --- |
| `@speechify/core` (`packages/core`) | The product. The `Recognizer` service loads the model once, then turns a `Stream` of audio into text, reporting each update. `run` is the whole program: it listens to the key stream, opens a scoped recording on each press, streams it into the recognizer, and pastes the result when the key is released. It declares the services it needs from the computer, `Keys`, `Microphone`, `Paste` and `Feedback`, plus one `PlatformError`. |
| `@speechify/os` (`packages/os`) | Live layers for those services, merged into one `Desktop` layer. Keys come from uiohook-napi. The microphone is an `arecord` (Linux) or `ffmpeg` (macOS) child process writing raw 16 kHz float audio. Pasting uses the system clipboard tool and a Ctrl+V or Cmd+V tap. Feedback prints to the terminal. |
| `@speechify/app` (`apps/speechify`) | Reads the model path, provides `Recognizer.layer(model)` and `Desktop` to `run`, and interrupts it on Ctrl+C. |
| `@speechify/e2e` (`tests/e2e`) | Replaces the `Desktop` layer with a replay: a key queue the test drives, a microphone that plays a recorded clip, and a paste that collects text. |

`core` uses no other project. `os` uses only `core`. Nothing uses the app.

## Decisions

- **Effect services and layers** are the plug-in points. `run` is written against service interfaces only, so the same program runs on the desktop and in the test. Later pipeline stages (audio to audio, audio to text, text to text) will be services in the same way.
- **Scoped resources.** The model, the session, each stream and each recorder process are acquired with `acquireRelease`, so interrupting the program (Ctrl+C) releases them in order.
- **transcribe.cpp through its official `transcribe-cpp` npm package**, which ships prebuilt native libraries. Nothing is compiled on install.
- **Parakeet Unified 0.6B (Q8_0)** is the reference model.
- **The microphone is a child process, not a native addon.** The popular Node microphone packages spawn the same tools, and the native ones have stale builds. Windows has no recorder yet.
- **Nx over npm workspaces.** Every project has a cached `typecheck`. `test` depends on its dependencies' `typecheck` and is never cached, because it runs a real model. Node 24 runs the TypeScript directly, so there is no build step. TypeScript is 6.0.3 because Nx 24.1 doesn't support 7.
- **Test clips** are eight Svarah recordings (Indian English, CC BY 4.0). The test passes if the pasted text averages at most 15% word error rate against the human transcripts. It runs under `node --test`. Its `model` target downloads the pinned model and checks its hash first, so local runs and CI use the same file.

## Known gaps

- Wayland: uiohook-napi sees keys only through XWayland.
- Pasting on Linux needs `xclip` or `wl-copy`/`wl-paste`. Only text is restored afterwards.
- No microphone on Windows yet.
