import { expect, test } from "@playwright/test"
import { openApp } from "./app.ts"

test("words can be added and removed, and are saved", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ kind: "Ready" }] })
  await page.getByRole("button", { name: "Words" }).click()
  await page.getByRole("textbox", { name: "Write it as" }).fill("Priya")
  await page.getByRole("textbox", { name: "Often heard as" }).fill("pria, pre ya")
  await page.getByRole("button", { name: "Add" }).click()
  const list = page.getByRole("list", { name: "Your words" })
  await expect(list.getByRole("listitem")).toContainText(["Priyaheard as pria, pre ya"])
  await expect.poll(app.vocabulary).toEqual([{ written: "Priya", heard: ["pria", "pre ya"] }])
  await page.getByRole("button", { name: "Remove Priya" }).click()
  await expect(list.getByRole("listitem")).toHaveCount(0)
  await expect.poll(app.vocabulary).toEqual([])
})
