import { expect, test } from "@playwright/test"
import { openApp } from "./app.ts"

test("settings show what is saved and save each change", async ({ page }) => {
  const app = await openApp(page, {
    replayed: [{ kind: "Ready" }],
    settings: { cleanup: true, bar: false, key: "RightShift", handsFree: false }
  })
  await page.getByRole("button", { name: "Settings" }).click()
  const cleanup = page.getByRole("checkbox", { name: /Clean up text/ })
  const bar = page.getByRole("checkbox", { name: /Show the bar/ })
  await expect(cleanup).toBeChecked()
  await expect(bar).not.toBeChecked()
  await cleanup.uncheck()
  await expect.poll(app.savedSettings).toEqual([{ cleanup: false, bar: false, key: "RightShift", handsFree: false }])
})

test("the same text dictated twice shows up twice in history", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ kind: "Ready" }] })
  await page.getByRole("button", { name: "History" }).click()
  const items = page.getByRole("list", { name: "Dictations" }).getByRole("listitem")
  for (const count of [1, 2]) {
    await page.evaluate(() => window.speechifyHistory.unshift({ text: "Same again.", at: Date.now(), words: 2 }))
    await app.say({ kind: "Finished", data: "Same again." })
    await expect(items).toHaveCount(count)
  }
})

test("the chosen key is saved and named on the status page", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ kind: "Ready" }] })
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
  await page.getByRole("button", { name: "Settings" }).click()
  await page.getByRole("combobox", { name: "Dictation key" }).selectOption("Right Alt")
  await page.getByRole("checkbox", { name: /Hands-free/ }).check()
  await expect.poll(async () => (await app.savedSettings()).at(-1)).toEqual({
    cleanup: true,
    bar: true,
    key: "RightAlt",
    handsFree: true
  })
  await page.getByRole("button", { name: "Status" }).click()
  await expect(page.getByRole("heading")).toHaveText("Hold Right Alt and speak, or tap it twice")
})
