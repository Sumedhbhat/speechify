import { expect, type Locator, test } from "@playwright/test"
import { openApp } from "./app.ts"

const insideOf = async (inner: Locator, outer: Locator) => {
  const [a, b] = await Promise.all([inner.boundingBox(), outer.boundingBox()])
  if (!a || !b) return false
  return a.x >= b.x - 1 && a.x + a.width <= b.x + b.width + 1
}

test("the bar shows the live end of what is being said", async ({ page }) => {
  await page.setViewportSize({ width: 420, height: 64 })
  const app = await openApp(page, { path: "/bar.html", replayed: [{ kind: "Ready" }] })
  const text = page.getByLabel("Live text")
  await app.say({ kind: "Heard", data: { committed: "Write the report ", tentative: "tomor" } })
  await expect(text).toHaveText("Write the report tomor")
  await app.say({
    kind: "Heard",
    data: { committed: "a long sentence that keeps going well past the width of the bar ", tentative: "newest" }
  })
  await expect(text).toContainText("newest")
  await expect.poll(() => insideOf(text.locator(".tentative"), text)).toBe(true)
  await app.say({ kind: "Finished", data: "Done." })
  await expect(text).toHaveText("")
})
