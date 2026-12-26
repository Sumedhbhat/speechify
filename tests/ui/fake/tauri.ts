import { emit } from "@tauri-apps/api/event"
import { mockIPC } from "@tauri-apps/api/mocks"
import type { Numbered } from "../../../packages/ui/src/bindings/Numbered.ts"
import type { Snapshot } from "../../../packages/ui/src/bindings/Snapshot.ts"

declare global {
  interface Window {
    speechifySnapshot: Snapshot
    speechifyHoldReplay?: boolean
    speechifyReleaseReplay: () => void
    speechifyEmit: (numbered: Numbered) => Promise<void>
  }
}

const replayReleased = new Promise<void>((release) => {
  window.speechifyReleaseReplay = release
})

const replay = async () => {
  if (window.speechifyHoldReplay) await replayReleased
  return window.speechifySnapshot
}

mockIPC((command) => {
  if (command === "replay") return replay()
  if (command === "plugin:app|version") return "0.1.0-test"
  throw new Error(`the fake Tauri has no command ${command}`)
}, { shouldMockEvents: true })

window.speechifyEmit = (numbered) => emit("speechify://event", numbered)
