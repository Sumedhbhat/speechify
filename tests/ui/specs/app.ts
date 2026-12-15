import { expect, type Page } from "@playwright/test"
import type { Entry } from "../../../packages/ui/src/bindings/Entry.ts"
import type { Event } from "../../../packages/ui/src/bindings/Event.ts"
import type { Settings } from "../../../packages/ui/src/bindings/Settings.ts"
import { fakeTauriScript } from "../fake/build.ts"

interface Options {
  readonly replayed?: Array<Event>
  readonly replayedUpTo?: number
  readonly holdReplay?: boolean
  readonly path?: string
  readonly history?: Array<Entry>
  readonly settings?: Settings
}

export const defaultSettings: Settings = {
  cleanup: true,
  bar: true,
  key: "RightShift",
  handsFree: false,
  polish: false,
  polishUrl: "http://127.0.0.1:11434",
  polishModel: "gemma3:4b"
}

export const openApp = async (
  page: Page,
  {
    replayed = [],
    replayedUpTo,
    holdReplay = false,
    path = "/",
    history = [],
    settings = defaultSettings
  }: Options = {}
) => {
  let seq = replayedUpTo ?? replayed.length
  await page.addInitScript((fake) => Object.assign(window, fake), {
    speechifySnapshot: { seq, events: replayed },
    speechifyHoldReplay: holdReplay,
    speechifyHistory: history,
    speechifySettings: settings,
    speechifySavedSettings: [],
    speechifyVocabulary: []
  })
  await page.addInitScript({ path: fakeTauriScript })
  await page.goto(path)
  const connected = () => expect(page.getByRole("main")).toHaveAttribute("data-connected", "true")
  if (!holdReplay) await connected()
  return {
    say: (event: Event) => page.evaluate((numbered) => window.speechifyEmit(numbered), { seq: ++seq, event }),
    sayLate: (event: Event, at: number) =>
      page.evaluate((numbered) => window.speechifyEmit(numbered), { seq: at, event }),
    savedSettings: () => page.evaluate(() => window.speechifySavedSettings),
    vocabulary: () => page.evaluate(() => window.speechifyVocabulary),
    releaseReplay: async () => {
      await page.evaluate(() => window.speechifyReleaseReplay())
      await connected()
    }
  }
}
