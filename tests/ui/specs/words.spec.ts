import { expect, test } from "@playwright/test"
import { openApp } from "./app.ts"

test("words can be added and removed, and every save lands even across pages", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ kind: "Ready" }] })
  const add = async (written: string, heard: string) => {
    await page.getByRole("textbox", { name: "Write it as" }).fill(written)
    await page.getByRole("textbox", { name: "Often heard as" }).fill(heard)
    await page.getByRole("button", { name: "Add" }).click()
  }
  await page.getByRole("button", { name: "Words" }).click()
  await add("Priya", "pria, pre ya")
  await add("Kubernetes", "")
  await page.getByRole("button", { name: "Status" }).click()
  await page.getByRole("button", { name: "Words" }).click()
  await add("C++", "c plus plus")
  const list = page.getByRole("list", { name: "Your words" })
  await expect(list.getByRole("listitem")).toContainText(["Priyaheard as pria, pre ya", "Kubernetes", "C++heard as"])
  await expect.poll(app.vocabulary).toEqual([
    { written: "Priya", heard: ["pria", "pre ya"] },
    { written: "Kubernetes", heard: [] },
    { written: "C++", heard: ["c plus plus"] }
  ])
  await page.getByRole("button", { name: "Remove Priya" }).click()
  await expect(list.getByRole("listitem")).toHaveCount(2)
  await expect.poll(app.vocabulary).toHaveLength(2)
})

test("a word that could not be saved stays in the form", async ({ page }) => {
  await openApp(page, { replayed: [{ kind: "Ready" }] })
  await page.getByRole("button", { name: "Words" }).click()
  await page.getByRole("textbox", { name: "Write it as" }).fill("Refused")
  await page.getByRole("button", { name: "Add" }).click()
  await expect(page.getByRole("alert")).toContainText("disk full")
  await expect(page.getByRole("textbox", { name: "Write it as" })).toHaveValue("Refused")
  await expect(page.getByRole("list", { name: "Your words" }).getByRole("listitem")).toHaveCount(0)
})
