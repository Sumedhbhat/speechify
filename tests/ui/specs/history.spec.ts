import type { Page } from "@playwright/test"
import type { Entry } from "../../../packages/ui/src/bindings/Entry.ts"
import { clip, clipWords, expect, test } from "./app.ts"

const noon = new Date(2026, 11, 15, 12, 0, 0)
const minutesAgo = (minutes: number) => noon.getTime() - minutes * 60_000

const history: Array<Entry> = [
  { text: "Send the report to Priya.", at: minutesAgo(1), words: 5 },
  { text: "Book a table for six.", at: minutesAgo(5), words: 5 },
  { text: "Remind me to call the bank tomorrow morning.", at: minutesAgo(9), words: 8 },
  { text: "Yesterday's note.", at: minutesAgo(24 * 60), words: 2 }
]

const tileRows = async (page: Page) => {
  const tops = await page.getByRole("list", { name: "Totals" }).getByRole("listitem").evaluateAll((tiles) =>
    tiles.map((tile) => Math.round(tile.getBoundingClientRect().top))
  )
  const counts = new Map<number, number>()
  for (const top of tops) counts.set(top, (counts.get(top) ?? 0) + 1)
  return [...counts.values()]
}

test.describe("with saved dictations", () => {
  test.use({ seed: { history } })

  test("history lists dictations newest first with totals that sit in even rows", async ({ page, open }) => {
    await page.clock.setFixedTime(noon)
    await page.setViewportSize({ width: 1200, height: 800 })
    await open()
    await page.getByRole("button", { name: "History" }).click()
    const items = page.getByRole("list", { name: "Dictations" }).getByRole("listitem")
    await expect(items).toHaveCount(4)
    await expect(items.first()).toContainText("Send the report to Priya.")
    const totals = page.getByRole("list", { name: "Totals" })
    await expect(totals.getByRole("listitem").filter({ hasText: "Words today" })).toContainText("18")
    await expect(totals.getByRole("listitem").filter({ hasText: "Longest" })).toContainText("8")
    await expect(totals.getByRole("listitem").filter({ hasText: /^\d+Dictations$/ })).toContainText("4")
    for (const [width, rows] of [[1200, [6]], [700, [3, 3]], [400, [2, 2, 2]]] as const) {
      await page.setViewportSize({ width, height: 800 })
      await expect.poll(() => tileRows(page)).toEqual(rows)
    }
  })
})

test("each dictation joins the history as it is pasted, even the same words twice", async ({ page, open, backend }) => {
  await open()
  await page.getByRole("button", { name: "History" }).click()
  const items = page.getByRole("list", { name: "Dictations" }).getByRole("listitem")
  await expect(items).toHaveCount(0)
  for (const count of [1, 2]) {
    await backend.dictate(clip)
    await expect(items).toHaveCount(count)
  }
  await expect(items).toContainText([clipWords, clipWords])
})
