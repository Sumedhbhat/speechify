import { expect, test } from "./app.ts"

const release = (version: string, day: number, branch?: string) => ({
  name: `Speechify ${version}${branch ? ` — Preview of ${branch}` : ""}`,
  tag_name: `v${version}`,
  draft: false,
  prerelease: version.includes("-"),
  published_at: `2026-12-${String(day).padStart(2, "0")}T00:00:00Z`,
  assets: [{ name: "update.json" }]
})

const current = release("0.2.0-preview.30", 20, "fix/shortcuts")
const older = release("0.2.0-preview.9", 10, "audio/stream")
const tampered = release("0.2.0-preview.8", 9, "audio/tampered")
const nightly = release("0.2.0-nightly.24", 18)
const stable = release("0.1.1", 15)

test.describe("on a preview", () => {
  test.use({
    seed: {
      installed: "0.2.0-preview.30",
      releases: {
        pages: [
          [current, { ...older, draft: true }, { ...older, assets: [] }, ...Array<unknown>(97).fill(nightly)],
          [stable, older]
        ]
      }
    }
  })

  test("only a chosen preview installs, including an older one on another page", async ({ page, open, backend }) => {
    await open()
    await page.getByRole("button", { name: "Settings" }).click()
    await expect(page.getByLabel("Update channel")).toHaveValue("Preview")
    await expect(page.getByText("Installed 0.2.0-preview.30 (Preview)")).toBeVisible()
    expect(await backend.releasePages()).toEqual([])
    await page.getByRole("button", { name: "Browse previews" }).click()
    await expect(page.getByRole("radio")).toHaveCount(1)
    await expect(page.getByRole("radio", { name: /fix\/shortcuts/ })).toBeDisabled()
    await page.getByRole("button", { name: "Load older previews" }).click()
    await expect(page.getByRole("radio")).toHaveCount(2)
    await page.getByRole("radio", { name: /audio\/stream.*0\.2\.0-preview\.9.*2026-12-10/ }).check()
    expect(await backend.releasePages()).toEqual([1, 2])
    await page.getByRole("button", { name: "Download 0.2.0-preview.9" }).click()
    const install = page.getByRole("button", { name: "Install 0.2.0-preview.9 and restart" })
    await expect(install).toBeVisible()
    await page.getByRole("button", { name: "Status" }).click()
    await page.getByRole("button", { name: "Settings" }).click()
    await expect(install).toBeEnabled()
    expect(await backend.installs()).toEqual([])
    await install.click()
    await expect(page.getByRole("status")).toHaveText("Restarting…")
    expect(await backend.installs()).toEqual(["0.2.0-preview.9"])
  })
})

test.describe("on a stable release", () => {
  test.use({
    seed: {
      installed: "0.1.0",
      releases: {
        latest: stable,
        pages: [Array<unknown>(100).fill(current), [older, release("0.2.0-nightly.7", 11), nightly]]
      }
    }
  })

  test("Stable offers the latest release, and a switch to Nightly is saved without installing", async ({ page, open, backend }) => {
    await open()
    await page.getByRole("button", { name: "Settings" }).click()
    await page.getByRole("button", { name: "Check for updates" }).click()
    await page.getByRole("radio", { name: /0\.1\.1/ }).check()
    await expect(page.getByRole("button", { name: "Download 0.1.1" })).toBeVisible()
    await page.getByLabel("Update channel").selectOption("Nightly")
    await expect(page.getByRole("button", { name: /Download/ })).toHaveCount(0)
    await expect.poll(async () => (await backend.savedSettings() as { channel?: string }).channel).toBe("Nightly")
    await page.reload()
    await page.getByRole("button", { name: "Settings" }).click()
    await expect(page.getByLabel("Update channel")).toHaveValue("Nightly")
    expect(await backend.releasePages()).toEqual([null])
    await page.getByRole("button", { name: "Check for updates" }).click()
    await expect(page.getByRole("radio")).toHaveCount(1)
    await expect(page.getByRole("radio", { name: /nightly\.24/ })).toBeVisible()
    expect(await backend.releasePages()).toEqual([null, 1, 2])
    expect(await backend.installs()).toEqual([])
  })
})

test.describe("when things go wrong", () => {
  test.use({
    seed: { releases: { latestFails: true, installFails: "Administrator access denied", pages: [[older, tampered]] } }
  })

  test("a refused check, a forged signature and a failed install each say why and allow a retry", async ({ page, open, backend }) => {
    await open()
    await page.getByRole("button", { name: "Settings" }).click()
    await page.getByRole("button", { name: "Check for updates" }).click()
    await expect(page.getByRole("alert")).toContainText("status 403")
    await page.getByLabel("Update channel").selectOption("Preview")
    await page.getByRole("button", { name: "Browse previews" }).click()
    await page.getByRole("radio", { name: /audio\/tampered/ }).check()
    await page.getByRole("button", { name: "Download 0.2.0-preview.8" }).click()
    await expect(page.getByRole("alert")).toContainText("signed for version 0.2.0-preview.9")
    await expect(page.getByRole("button", { name: /Install/ })).toHaveCount(0)
    await page.getByRole("radio", { name: /audio\/stream/ }).check()
    const download = page.getByRole("button", { name: "Download 0.2.0-preview.9" })
    await download.click()
    await page.getByRole("button", { name: "Install 0.2.0-preview.9 and restart" }).click()
    await expect(page.getByRole("alert")).toContainText("Administrator access denied")
    await expect(download).toBeEnabled()
    expect(await backend.installs()).toEqual([])
  })
})
