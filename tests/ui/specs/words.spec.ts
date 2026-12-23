import { clip, expect, test } from "./app.ts"

test("words can be added and removed, every save lands even across pages, and the next dictation spells them", async ({ page, open, backend }) => {
  await open()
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
  await add("BRAND", "brand")
  const list = page.getByRole("list", { name: "Your words" })
  await expect(list.getByRole("listitem")).toContainText(["Priyaheard as pria, pre ya", "Kubernetes", "BRANDheard as"])
  await expect.poll(backend.savedVocabulary).toEqual([
    { written: "Priya", heard: ["pria", "pre ya"] },
    { written: "Kubernetes", heard: [] },
    { written: "BRAND", heard: ["brand"] }
  ])
  await page.getByRole("button", { name: "Remove Priya" }).click()
  await expect(list.getByRole("listitem")).toHaveCount(2)
  await expect.poll(backend.savedVocabulary).toHaveLength(2)
  await page.getByRole("button", { name: "Status" }).click()
  await backend.dictate(clip)
  await expect(page.getByLabel("Last dictation")).toContainText("BRAND")
})

test.describe("when the disk refuses the word list", () => {
  test.use({ seed: { blocked: ["vocabulary.partial"] } })

  test("a word that could not be saved stays in the form", async ({ page, open }) => {
    await open()
    await page.getByRole("button", { name: "Words" }).click()
    await page.getByRole("textbox", { name: "Write it as" }).fill("Refused")
    await page.getByRole("button", { name: "Add" }).click()
    await expect(page.getByRole("alert")).toBeVisible()
    await expect(page.getByRole("textbox", { name: "Write it as" })).toHaveValue("Refused")
    await expect(page.getByRole("list", { name: "Your words" }).getByRole("listitem")).toHaveCount(0)
  })
})
