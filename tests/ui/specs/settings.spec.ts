import { clip, clipWords, defaultSettings, expect, test } from "./app.ts"

test.describe("with the bar switched off", () => {
  test.use({ seed: { settings: { ...defaultSettings, bar: false } } })

  test("settings show what is saved and save each change", async ({ page, open, backend }) => {
    await open()
    await page.getByRole("button", { name: "Settings" }).click()
    const cleanup = page.getByRole("checkbox", { name: /Clean up text/ })
    await expect(cleanup).toBeChecked()
    await expect(page.getByRole("checkbox", { name: /Show the bar/ })).not.toBeChecked()
    await cleanup.uncheck()
    await expect.poll(backend.savedSettings).toEqual({ ...defaultSettings, cleanup: false, bar: false })
    await page.getByRole("checkbox", { name: /Use learned words/ }).check()
    await page.getByRole("checkbox", { name: /Keep recordings/ }).uncheck()
    await expect.poll(backend.savedSettings).toEqual({
      ...defaultSettings,
      cleanup: false,
      bar: false,
      learnedWords: true,
      keepRecordings: false
    })
    await page.reload()
    await page.getByRole("button", { name: "Settings" }).click()
    await expect(page.getByRole("checkbox", { name: /Clean up text/ })).not.toBeChecked()
  })
})

test("a newly chosen key is named on the status page and dictates straight away", async ({ page, open, backend }) => {
  await open()
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
  await page.getByRole("button", { name: "Settings" }).click()
  await page.getByRole("combobox", { name: "Dictation key" }).selectOption("Right Alt")
  await page.getByRole("checkbox", { name: /Hands-free/ }).check()
  await expect.poll(backend.savedSettings).toEqual({ ...defaultSettings, key: "RightAlt", handsFree: true })
  await page.getByRole("button", { name: "Status" }).click()
  await expect(page.getByRole("heading")).toHaveText("Hold Right Alt and speak, or tap it twice")
  await backend.dictate(clip)
  await expect(page.getByLabel("Last dictation")).toHaveText(clipWords)
})

test.describe("with a language model", () => {
  test.use({ seed: { languageModel: { answer: "Are water bottles available in any other brand?" } } })

  test("the language model can be switched on and pointed at a server, and polishes the next dictation", async ({ page, open, backend }) => {
    await open()
    await page.getByRole("button", { name: "Settings" }).click()
    await page.getByRole("checkbox", { name: /Polish with a language model/ }).check()
    const server = page.getByRole("textbox", { name: "Polishing server" })
    const address = await server.inputValue()
    await server.fill("http://127.0.0.1:8080/v1")
    await server.press("Enter")
    const model = page.getByRole("textbox", { name: "Polishing model" })
    await model.fill("qwen3:4b")
    await model.blur()
    await expect.poll(backend.savedSettings).toEqual({
      ...defaultSettings,
      polish: true,
      polishUrl: "http://127.0.0.1:8080/v1",
      polishModel: "qwen3:4b"
    })
    await server.fill(address)
    await server.press("Enter")
    await expect.poll(async () => (await backend.savedSettings() as { polishUrl: string }).polishUrl).toBe(address)
    await page.getByRole("button", { name: "Status" }).click()
    await backend.dictate(clip)
    await expect(page.getByLabel("Last dictation")).toHaveText("Are water bottles available in any other brand?")
    await expect.poll(backend.pasted).toEqual(["Are water bottles available in any other brand?"])
  })
})
