import { expect, test } from "../support/test.ts";
import { emitDesktopEvent } from "../support/ui.ts";

const testBar = test.extend<{
  barRequests: { actions: unknown[]; hitRegions: unknown[]; failNextHit: boolean };
}>({
  entryPoint: "/bar.html",
  barRequests: async ({}, use) => use({ actions: [], hitRegions: [], failNextHit: false }),
  mockCommand: async ({ barRequests }, use) => {
    await use({
      reply(command, args) {
        if (command === "bar_action") {
          barRequests.actions.push(args.action);
          return { value: null };
        }
        if (command === "bar_hit") {
          barRequests.hitRegions.push(args.rects);
          if (barRequests.failNextHit) {
            barRequests.failNextHit = false;
            return { error: "Could not register the bar's click targets." };
          }
          return { value: null };
        }
      },
    });
  },
});

testBar.describe("Dictation bar", () => {
  testBar(
    "sends finish and cancel actions and renders processing, busy, and completion states",
    async ({ page, barRequests }) => {
      const start = page.getByRole("button", { name: "Click to dictate" });
      await expect(start).toBeVisible();

      await test.step("Finish and cancel reach the desktop while dictation is active", async () => {
        await emitDesktopEvent(page, "bar", { state: "listening", command: false, locked: true });
        await expect(start).toHaveCount(0);
        await page.getByRole("button", { name: "Finish dictation" }).click();
        await expect.poll(() => barRequests.actions).toEqual(["click"]);
        await page.getByRole("button", { name: "Cancel dictation" }).click();
        await expect.poll(() => barRequests.actions).toEqual(["click", "cancel"]);
      });

      await test.step("Render the desktop's processing state and busy notice", async () => {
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
    },
  );

  testBar(
    "announces a speech model error and sends another dictation request on retry",
    async ({ page, barRequests }) => {
      const start = page.getByRole("button", { name: "Click to dictate" });
      await start.click();
      await expect.poll(() => barRequests.actions).toEqual(["click"]);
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
      await expect.poll(() => barRequests.actions).toEqual(["click", "click"]);
    },
  );

  testBar(
    "shows the desktop hover hint and sends an undo request for a cancelled dictation",
    async ({ page, barRequests }) => {
      const start = page.getByRole("button", { name: "Click to dictate" });
      await expect(start).toBeVisible();
      await emitDesktopEvent(page, "bar-hover", true);
      await expect(start.getByText("Click to dictate")).toHaveCSS("opacity", "1");
      await emitDesktopEvent(page, "bar-hover", false);
      await expect(start.getByText("Click to dictate")).toHaveCSS("opacity", "0");
      await emitDesktopEvent(page, "bar", {
        state: "notice",
        message: "Dictation cancelled",
        error: false,
        undo: true,
      });
      await page.getByRole("button", { name: "Undo" }).click();
      await expect.poll(() => barRequests.actions).toEqual(["undo"]);
    },
  );

  testBar(
    "retries registering the same click targets after a desktop error",
    async ({ page, barRequests }) => {
      await expect.poll(() => barRequests.hitRegions.length).toBeGreaterThan(0);
      barRequests.failNextHit = true;
      await page.setViewportSize({ width: 1000, height: 600 });
      await expect.poll(() => barRequests.failNextHit).toBe(false);
      const failed = barRequests.hitRegions.at(-1);
      await expect
        .poll(async () => {
          await page.evaluate(() => window.dispatchEvent(new Event("resize")));
          return barRequests.hitRegions.filter(
            (rects) => JSON.stringify(rects) === JSON.stringify(failed),
          ).length;
        })
        .toBeGreaterThanOrEqual(2);
    },
  );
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
