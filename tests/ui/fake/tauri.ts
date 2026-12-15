import { emit } from "@tauri-apps/api/event"
import { mockIPC } from "@tauri-apps/api/mocks"
import type { Entry } from "../../../packages/ui/src/bindings/Entry.ts"
import type { Numbered } from "../../../packages/ui/src/bindings/Numbered.ts"
import type { Settings } from "../../../packages/ui/src/bindings/Settings.ts"
import type { Snapshot } from "../../../packages/ui/src/bindings/Snapshot.ts"
import type { Term } from "../../../packages/ui/src/bindings/Term.ts"

declare global {
  interface Window {
    speechifySnapshot: Snapshot
    speechifyHistory: Array<Entry>
    speechifySettings: Settings
    speechifySavedSettings: Array<Settings>
    speechifyVocabulary: Array<Term>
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

const slowly = <T>(save: () => T) =>
  new Promise<T>((resolve, reject) =>
    setTimeout(() => {
      try {
        resolve(save())
      } catch (error) {
        reject(error)
      }
    }, saveMillis)
  )

const slowSave = (settings: Settings) => slowly(() => void window.speechifySavedSettings.push(settings))

const refusedWord = "Refused"

const slowSaveTerms = (terms: Array<Term>) =>
  slowly(() => {
    if (terms.some((term) => term.written === refusedWord)) throw new Error("disk full")
    window.speechifyVocabulary = terms
    return terms
  })

mockIPC((command, args) => {
  if (command === "replay") return replay()
  if (command === "plugin:app|version") return "0.1.0-test"
  if (command === "history") return window.speechifyHistory
  if (command === "settings") return window.speechifySettings
  if (command === "set_settings") return slowSave((args as { settings: Settings }).settings)
  if (command === "vocabulary") return window.speechifyVocabulary
  if (command === "set_vocabulary") return slowSaveTerms((args as { terms: Array<Term> }).terms)
  throw new Error(`the fake Tauri has no command ${command}`)
}, { shouldMockEvents: true })

window.speechifyEmit = (numbered) => emit("speechify://event", numbered)
