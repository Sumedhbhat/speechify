import { expect, test } from "@playwright/test"
import { emit, openApp } from "./tauri.ts"

test("the window follows the model from download to ready", async ({ page }) => {
  await openApp(page)
  await emit(page, { kind: "Downloading", data: { received: 50, total: 100 } })
  await expect(page.getByRole("heading")).toHaveText("Downloading the speech model")
  await expect(page.getByRole("progressbar", { name: "Download" })).toHaveAttribute("value", "0.5")
  await emit(page, { kind: "Loading" })
  await expect(page.getByRole("heading")).toHaveText("Loading the speech model")
  await emit(page, { kind: "Ready" })
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
})

test("live text shows while dictating, then the pasted text stays", async ({ page }) => {
  await openApp(page, [{ kind: "Ready" }])
  await emit(page, { kind: "Heard", data: { committed: "Hello ", tentative: "wor" } })
  await expect(page.getByRole("heading")).toHaveText("Listening")
  await expect(page.getByLabel("Live text")).toHaveText("Hello wor")
  await emit(page, { kind: "Finished", data: "Hello world." })
  await expect(page.getByLabel("Last dictation")).toHaveText("Hello world.")
  await expect(page.getByLabel("Live text")).toHaveCount(0)
})

test("opening the window later shows what already happened", async ({ page }) => {
  await openApp(page, [{ kind: "Finished", data: "Earlier text." }, { kind: "Ready" }])
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
  await expect(page.getByLabel("Last dictation")).toHaveText("Earlier text.")
  await emit(page, { kind: "Failed", data: "the microphone failed" })
  await expect(page.getByRole("alert")).toHaveText("the microphone failed")
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
})

test("a failure while starting stops the app", async ({ page }) => {
  await openApp(page, [{ kind: "Failed", data: "cannot read the keyboard" }])
  await expect(page.getByRole("heading")).toHaveText("Speechify stopped")
  await expect(page.getByRole("alert")).toHaveText("cannot read the keyboard")
})
