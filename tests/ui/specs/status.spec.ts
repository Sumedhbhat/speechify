import { clip, clipWords, defaultSettings, expect, test } from "./app.ts"

test.describe("a first start", () => {
  test.use({ seed: { download: true } })

  test("the window follows the model from download to ready", async ({ page, open, backend }) => {
    await open()
    await expect(page.getByRole("heading")).toHaveText("Downloading the speech model")
    await expect(page.getByRole("progressbar", { name: "Download" })).toHaveAttribute("value", /^0\.00/)
    await backend.finishDownload()
    await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak", { timeout: 90_000 })
    await expect(page.getByText(/^Speechify \d+\.\d+\.\d+/)).toBeVisible()
  })
})

test("live text shows while dictating, then the pasted text and how long it took", async ({ page, open, backend }) => {
  await open()
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
  await backend.press()
  await backend.speak(clip)
  await expect(page.getByRole("heading")).toHaveText("Listening")
  await expect(page.getByLabel("Live text")).toHaveText(/\w/)
  await backend.release()
  await expect(page.getByLabel("Last dictation")).toHaveText(clipWords)
  await expect(page.getByLabel("Live text")).toHaveCount(0)
  await expect(page.getByLabel("Speed")).toHaveText(
    /^Pasted \d+\.\d s after you stopped dictating: recognition \d+ ms, cleanup \d+ ms, paste \d+ ms$/
  )
  const last = await page.getByLabel("Last dictation").textContent()
  await expect.poll(backend.pasted).toEqual([last])
})

test("a window that opens later catches up, and live events are neither lost nor undone", async ({ page, open, backend }) => {
  await backend.dictate(clip)
  await expect.poll(backend.pasted).toHaveLength(1)
  const late = await open({ holdReplay: true })
  await expect.poll(() => page.evaluate(() => window.speechifyReplayAnswered)).toBe(true)
  await backend.press()
  await backend.speak(clip)
  await late.releaseReplay()
  await expect(page.getByRole("heading")).toHaveText("Listening")
  await expect(page.getByLabel("Last dictation")).toHaveCount(0)
  await expect(page.getByLabel("Live text")).toHaveText(/\w/)
  await backend.release()
  await expect(page.getByLabel("Last dictation")).toHaveText(clipWords)
})

test("a microphone that breaks off is shown as a failure, and the next dictation still works", async ({ page, open, backend }) => {
  await open()
  await backend.press()
  await backend.speak(clip)
  await backend.unplugMicrophone()
  await expect(page.getByRole("alert")).toContainText("the microphone was unplugged")
  await backend.release()
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
  await backend.dictate(clip)
  await expect(page.getByLabel("Last dictation")).toHaveText(clipWords)
  await expect(page.getByRole("alert")).toHaveCount(0)
  await expect.poll(backend.pasted).toHaveLength(1)
})

test.describe("without a keyboard", () => {
  test.use({ seed: { keyboardFails: "cannot read the keyboard" } })

  test("a failure while starting stops the app", async ({ page, open }) => {
    await open()
    await expect(page.getByRole("heading")).toHaveText("Speechify stopped")
    await expect(page.getByRole("alert")).toHaveText("cannot read the keyboard")
  })
})

test.describe("with a language model that changes the numbers", () => {
  test.use({
    seed: {
      settings: { ...defaultSettings, polish: true },
      languageModel: { answer: "Are 42 water bottles available in another brand?", held: true }
    }
  })

  test("polishing shows while the model works, and a refused answer is a notice, not an error", async ({ page, open, backend }) => {
    await open()
    await backend.dictate(clip)
    await expect(page.getByRole("heading")).toHaveText("Polishing")
    await backend.letTheModelAnswer()
    await expect(page.getByRole("status")).toHaveText(/^Pasted without polishing: /)
    await expect(page.getByRole("alert")).toHaveCount(0)
    await expect(page.getByLabel("Last dictation")).toHaveText(clipWords)
    await expect(page.getByLabel("Speed")).toContainText("polish")
    expect(await backend.chats()).toHaveLength(1)
  })
})
