import { expect, type Page, test as base } from "@playwright/test"
import type { Settings } from "../../../packages/ui/src/bindings/Settings.ts"
import { type Backend, type Seed, startBackend } from "../harness/backend.ts"
import { collecting, coverage } from "../harness/coverage.ts"
import { transportScript } from "../harness/setup.ts"

export { expect }

export const defaultSettings: Settings = {
  cleanup: true,
  bar: true,
  key: "RightShift",
  handsFree: false,
  polish: false,
  polishUrl: "http://127.0.0.1:11434",
  polishModel: "gemma3:4b",
  keepRecordings: true,
  learnedWords: false
}

export const clip = "svarah-3048.wav"
export const clipWords = /water bottles available in any other brand/i

interface Open {
  readonly path?: string
  readonly holdReplay?: boolean
}

export const test = base.extend<{ seed: Seed; backend: Backend; open: (options?: Open) => Promise<Window> }>({
  seed: [{}, { option: true }],
  backend: async ({ seed }, use, testInfo) => {
    const backend = await startBackend(seed, testInfo.outputPath("speechify"))
    await use(backend)
    await backend.quit()
  },
  page: async ({ page }, use) => {
    if (collecting) await page.coverage.startJSCoverage({ resetOnNavigation: false })
    await use(page)
    if (!collecting) return
    const covered = await page.coverage.stopJSCoverage()
    if (covered.length > 0) await coverage().add(covered)
  },
  open: async ({ page, backend }, use) => {
    await use((options) => openWindow(page, backend, options))
  }
})

type Window = Awaited<ReturnType<typeof openWindow>>

const openWindow = async (page: Page, backend: Backend, { path = "/", holdReplay = false }: Open = {}) => {
  const label = path.includes("bar") ? "bar" : "main"
  await page.addInitScript((harness) => Object.assign(window, { speechifyHarness: harness }), {
    url: backend.url,
    label,
    holdReplay
  })
  await page.addInitScript({ path: transportScript })
  await page.goto(path)
  const connected = () => expect(page.getByRole("main")).toHaveAttribute("data-connected", "true")
  if (!holdReplay) await connected()
  return {
    releaseReplay: async () => {
      await page.evaluate(() => window.speechifyReleaseReplay())
      await connected()
    }
  }
}
