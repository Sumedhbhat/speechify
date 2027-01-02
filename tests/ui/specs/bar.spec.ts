import type { Locator } from "@playwright/test"
import { expect, test } from "./app.ts"

const insideOf = async (inner: Locator, outer: Locator) => {
  const [a, b] = await Promise.all([inner.boundingBox(), outer.boundingBox()])
  if (!a || !b) return false
  return a.x >= b.x - 1 && a.x + a.width <= b.x + b.width + 1
}

test("the bar shows the live end of what is being said, then clears", async ({ page, open, backend }) => {
  await page.setViewportSize({ width: 420, height: 64 })
  await open({ path: "/bar.html" })
  const text = page.getByLabel("Live text")
  await backend.press()
  await backend.speak("svarah-4492.wav")
  await expect(text).toHaveText(/\w/)
  await expect.poll(() => insideOf(text.locator(".tentative"), text)).toBe(true)
  await backend.release()
  await expect(text).toHaveText("")
})
