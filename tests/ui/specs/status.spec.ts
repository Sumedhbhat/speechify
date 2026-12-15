import { expect, test } from "@playwright/test"
import { openApp } from "./app.ts"

test("the window follows the model from download to ready", async ({ page }) => {
  const app = await openApp(page)
  await app.say({ kind: "Downloading", data: { received: 50, total: 100 } })
  await expect(page.getByRole("heading")).toHaveText("Downloading the speech model")
  await expect(page.getByRole("progressbar", { name: "Download" })).toHaveAttribute("value", "0.5")
  await app.say({ kind: "Loading" })
  await expect(page.getByRole("heading")).toHaveText("Loading the speech model")
  await app.say({ kind: "Ready" })
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
  await expect(page.getByText("Speechify 0.1.0-test")).toBeVisible()
})

test("live text shows while dictating, then the pasted text stays", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ kind: "Ready" }] })
  await app.say({ kind: "Heard", data: { committed: "Hello ", tentative: "wor" } })
  await expect(page.getByRole("heading")).toHaveText("Listening")
  await expect(page.getByLabel("Live text")).toHaveText("Hello wor")
  await app.say({ kind: "Finished", data: "Hello world." })
  await expect(page.getByLabel("Last dictation")).toHaveText("Hello world.")
  await expect(page.getByLabel("Live text")).toHaveCount(0)
})

test("opening the window later shows what already happened", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ kind: "Finished", data: "Earlier text." }, { kind: "Ready" }] })
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
  await expect(page.getByLabel("Last dictation")).toHaveText("Earlier text.")
  await app.say({ kind: "Failed", data: "the microphone failed" })
  await expect(page.getByRole("alert")).toHaveText("the microphone failed")
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
})

test("a failure while starting stops the app", async ({ page }) => {
  await openApp(page, { replayed: [{ kind: "Failed", data: "cannot read the keyboard" }] })
  await expect(page.getByRole("heading")).toHaveText("Speechify stopped")
  await expect(page.getByRole("alert")).toHaveText("cannot read the keyboard")
})

test("events that arrive while the window catches up are neither lost nor undone", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ kind: "Ready" }], replayedUpTo: 5, holdReplay: true })
  await app.sayLate({ kind: "Loading" }, 4)
  await app.sayLate({ kind: "Heard", data: { committed: "Late ", tentative: "words" } }, 6)
  await app.releaseReplay()
  await expect(page.getByRole("heading")).toHaveText("Listening")
  await expect(page.getByLabel("Live text")).toHaveText("Late words")
})

test("a window opened in the middle of a dictation shows the live text", async ({ page }) => {
  await openApp(page, {
    replayed: [{ kind: "Ready" }, { kind: "Heard", data: { committed: "Half ", tentative: "way" } }]
  })
  await expect(page.getByRole("heading")).toHaveText("Listening")
  await expect(page.getByLabel("Live text")).toHaveText("Half way")
})

test("a failure after the last dictation is shown to a window that opens later", async ({ page }) => {
  await openApp(page, {
    replayed: [{ kind: "Finished", data: "Pasted?" }, { kind: "Ready" }, { kind: "Failed", data: "the paste failed" }]
  })
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
  await expect(page.getByRole("alert")).toHaveText("the paste failed")
})

test("polishing shows while the model works, and a skipped polish is a notice, not an error", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ kind: "Ready" }] })
  await app.say({ kind: "Heard", data: { committed: "send it to priya", tentative: "" } })
  await app.say({ kind: "Polishing" })
  await expect(page.getByRole("heading")).toHaveText("Polishing")
  await app.say({ kind: "Finished", data: "Send it to Priya" })
  await app.say({ kind: "Unpolished", data: "the language model's answer changed a number" })
  await expect(page.getByRole("status")).toHaveText(
    "Pasted without polishing: the language model's answer changed a number"
  )
  await expect(page.getByRole("alert")).toHaveCount(0)
  await expect(page.getByRole("heading")).toHaveText("Hold Right Shift and speak")
})

test("how long the last dictation took after the key came up is shown", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ kind: "Ready" }] })
  await app.say({ kind: "Finished", data: "Send it to Priya" })
  await app.say({
    kind: "Timed",
    data: { recognitionMs: 420, cleanupMs: 3, polishMs: 1250, pasteMs: 80, totalMs: 1753 }
  })
  await expect(page.getByLabel("Speed")).toHaveText(
    "Pasted 1.8 s after you stopped dictating: recognition 420 ms, cleanup 3 ms, polish 1250 ms, paste 80 ms"
  )
})
