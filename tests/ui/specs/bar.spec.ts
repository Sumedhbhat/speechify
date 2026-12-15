import { expect, test } from "@playwright/test"
import { openApp } from "./app.ts"

test("the bar shows the live end of what is being said", async ({ page }) => {
  const app = await openApp(page, { path: "/bar.html", replayed: [{ kind: "Ready" }] })
  const bar = page.getByLabel("Live text")
  await app.say({ kind: "Heard", data: { committed: "Write the report ", tentative: "tomor" } })
  await expect(bar).toHaveText("Write the report tomor")
  await app.say({ kind: "Heard", data: { committed: "x".repeat(80), tentative: " and then" } })
  await expect(bar).toHaveText(`${"x".repeat(51)} and then`)
  await app.say({ kind: "Finished", data: "Done." })
  await expect(bar).toHaveText("")
})
