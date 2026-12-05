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

const testClipboard = test.extend({
  entryPoint: "/bar.html",
  mockCommand: async ({}, use) => {
    let failed = false;
    await use({
      reply(command, args) {
        if (command === "bar_hit" || command === "bar_action") return { value: null };
        if (command !== "copy_text") return;
        expect(args.text).toBe("Copy this exact transcript.");
        if (!failed) {
          failed = true;
          return { error: "The clipboard was busy." };
        }
        return { value: null };
      },
    });
  },
});

testClipboard.describe("Dictation recovery", () => {
  testClipboard(
    "keeps fallback text when copying fails and closes the card after a retry",
    async ({ page }) => {
      await expect(page.getByRole("button", { name: "Click to dictate" })).toBeVisible();
      await emitDesktopEvent(page, "bar", {
        state: "card",
        text: "Copy this exact transcript.",
        message: "Speechify could not paste into the focused app.",
      });
      const card = page.getByRole("dialog", { name: "Dictated text" });
      const copy = card.getByRole("button", { name: "Copy", exact: true });
      await expect(card.getByText("Speechify could not paste into the focused app.")).toBeVisible();
      await copy.click();
      await expect(card.getByText("The clipboard was busy.")).toBeVisible();
      await expect(card.getByText("Copy this exact transcript.")).toBeVisible();
      await copy.click();
      await expect(card.getByRole("button", { name: "Copied" })).toBeVisible();
      await expect(card).toHaveCount(0);
    },
  );
});
