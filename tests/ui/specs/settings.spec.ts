import { expect, test } from "@playwright/test"
import { openApp } from "./app.ts"

test("settings show what is saved and save each change", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ kind: "Ready" }], settings: { cleanup: true, bar: false } })
  await page.getByRole("button", { name: "Settings" }).click()
  const cleanup = page.getByRole("checkbox", { name: /Clean up text/ })
  const bar = page.getByRole("checkbox", { name: /Show the bar/ })
  await expect(cleanup).toBeChecked()
  await expect(bar).not.toBeChecked()
  await cleanup.uncheck()
  await expect.poll(app.savedSettings).toEqual([{ cleanup: false, bar: false }])
})
