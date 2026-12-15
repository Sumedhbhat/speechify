import { emit } from "@tauri-apps/api/event"
import { mockIPC } from "@tauri-apps/api/mocks"
import type { Entry } from "../../../packages/ui/src/bindings/Entry.ts"
import type { Numbered } from "../../../packages/ui/src/bindings/Numbered.ts"
import type { Settings } from "../../../packages/ui/src/bindings/Settings.ts"
import type { Snapshot } from "../../../packages/ui/src/bindings/Snapshot.ts"
import type { Word } from "../../../packages/ui/src/bindings/Word.ts"

declare global {
  interface Window {
    speechifySnapshot: Snapshot
    speechifyHistory: Array<Entry>
    speechifySettings: Settings
    speechifySavedSettings: Array<Settings>
    speechifyVocabulary: Array<Word>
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

const saveMillis = 150

const slowSave = (settings: Settings) =>
  new Promise<void>((resolve) =>
    setTimeout(() => {
      window.speechifySavedSettings.push(settings)
      resolve()
    }, saveMillis)
  )

mockIPC((command, args) => {
  if (command === "replay") return replay()
  if (command === "plugin:app|version") return "0.1.0-test"
  if (command === "history") return window.speechifyHistory
  if (command === "settings") return window.speechifySettings
  if (command === "set_settings") return slowSave((args as { settings: Settings }).settings)
  if (command === "vocabulary") return window.speechifyVocabulary
  if (command === "set_vocabulary") {
    window.speechifyVocabulary = (args as { words: Array<Word> }).words
    return undefined
  }
  throw new Error(`the fake Tauri has no command ${command}`)
}, { shouldMockEvents: true })

window.speechifyEmit = (numbered) => emit("speechify://event", numbered)
