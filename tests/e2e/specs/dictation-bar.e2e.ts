import { expect, test } from "../support/test.ts";
import { emitDesktopEvent } from "../support/ui.ts";

test.describe("Dictation bar", () => {
  test.use({
    entryPoint: "/bar.html",
    mockCommand: {
      reply(command) {
        if (command === "bar_hit" || command === "bar_action") return { value: null };
      },
    },
  });

  test("offers finish and cancel during dictation and shows the busy notice while processing", async ({
    page,
  }) => {
    const start = page.getByRole("button", { name: "Click to dictate" });
    await expect(start).toBeVisible();

    await test.step("An active dictation offers controls for the current recording", async () => {
      await emitDesktopEvent(page, "bar", { state: "listening", command: false, locked: true });
      await expect(start).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Cancel dictation" })).toBeVisible();
      await page.getByRole("button", { name: "Finish dictation" }).click();
    });

    await test.step("A second shortcut attempt shows that the previous dictation is still processing", async () => {
      await emitDesktopEvent(page, "bar", { state: "processing" });
      await expect(page.getByText("Working on it", { exact: true })).toBeAttached();
      await expect(start).toHaveCount(0);
      await emitDesktopEvent(page, "bar", {
        state: "notice",
        message: "Still working on your last dictation",
        error: false,
        undo: false,
      });
      await expect(page.getByRole("status")).toHaveText("Still working on your last dictation");
    });

    await test.step("Report completion and return to the idle bar", async () => {
      await emitDesktopEvent(page, "bar", { state: "done", words: 3 });
      await expect(page.getByText("3 words", { exact: true }).first()).toBeVisible();
      await expect(page.getByRole("status")).toHaveCount(0);
      await expect(start).toBeVisible();
    });
  });

  test("announces a speech model error and lets the user start another attempt", async ({
    page,
  }) => {
    const start = page.getByRole("button", { name: "Click to dictate" });
    await start.click();
    await emitDesktopEvent(page, "bar", { state: "processing" });
    await emitDesktopEvent(page, "bar", {
      state: "notice",
      message: "The speech model could not be loaded.",
      error: true,
      undo: false,
    });
    await expect(page.getByRole("alert")).toHaveText("The speech model could not be loaded.");
    await expect(start).toBeEnabled();
    await start.click();
  });
});
