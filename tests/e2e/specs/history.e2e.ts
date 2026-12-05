import { expect, test } from "../support/test.ts";
import { emitDesktopEvent, entry } from "../support/ui.ts";

test.describe("History", () => {
  test("shows the seeded dictations with their apps and flags", async ({ page }) => {
    await expect(page.locator(".history .entry")).toHaveCount(4);
    await expect(page.locator(".stats")).toContainText("Words this week");
    await expect(entry(page, "get hub").locator(".entry-app")).toHaveText("Slack");
    await expect(entry(page, "user count").locator(".chip.warn")).toHaveText("Flagged");
  });

  test("finds dictations by what was said", async ({ page }) => {
    const search = page.getByLabel("Search history");
    const entries = page.locator(".history .entry");
    await expect(entries).toHaveCount(4);

    await test.step("Search for Priya", async () => {
      await search.fill("Priya");
      await expect(entries).toHaveCount(1);
      await expect(entries).toContainText(["Hi Priya"]);
    });

    await test.step("Try an unmatched search, then clear it", async () => {
      await search.fill("zebra crossing");
      await expect(page.getByText("Nothing matches")).toBeVisible();
      await search.clear();
      await expect(entries).toHaveCount(4);
    });
  });

  test("shows what the recogniser heard next to what was typed", async ({ page }) => {
    const row = entry(page, "get hub");
    await row.locator('[data-action="details"]').click();
    await expect(row.locator("dl.detail")).toContainText(
      "i pushed the fix to get hub can you review it",
    );
    await expect(row.locator("dl.detail")).toContainText("Typed into the app");
  });

  test("shows where the time went after releasing the dictation shortcut", async ({ page }) => {
    const row = entry(page, "get hub");
    await row.getByRole("button", { name: "Show details" }).click();
    await expect(
      row.getByText("0.10 s + 0.21 s + 0.07 s = 0.38 s", { exact: false }),
    ).toBeVisible();
    await expect(
      row.getByText("stop mic 20 ms → speech 100 ms → clean-up 210 ms → paste 50 ms"),
    ).toBeVisible();
    await expect(
      row.getByText("load 25 ms, prompt 45 ms / 80 tokens, answer 130 ms / 11 tokens"),
    ).toBeVisible();
    await row.getByRole("button", { name: "Hide details" }).click();
    await expect(row.getByText("Wait", { exact: true })).toHaveCount(0);
  });

  test("keeps an open draft when new history arrives and discards it on cancel", async ({
    page,
  }) => {
    const row = entry(page, "get hub");
    await row.getByRole("button", { name: "Edit" }).click();
    const editor = page.getByRole("textbox", { name: "Corrected text" });
    await editor.fill("Keep this draft until I cancel.");
    await emitDesktopEvent(page, "history-changed", null);
    await expect(editor).toHaveValue("Keep this draft until I cancel.");
    await page.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(editor).toHaveCount(0);
    await expect(row).toContainText("I pushed the fix to get hub.");
  });

  test("explains that an expired recording is unavailable", async ({ page }) => {
    await entry(page, "get hub").getByRole("button", { name: "Play recording" }).click();
    await expect(page.getByText("This recording is no longer available.")).toBeVisible();
  });

  test("keeps flags and deletions after reopening the page", async ({ page }) => {
    await test.step("Flag Priya's dictation and delete the late arrival", async () => {
      await entry(page, "Hi Priya").getByRole("button", { name: "Flag" }).click();
      await expect(entry(page, "Hi Priya").getByText("Flagged")).toBeVisible();
      await entry(page, "Running 10 minutes late").getByRole("button", { name: "Delete" }).click();
      await expect(page.locator(".history .entry")).toHaveCount(3);
    });

    await test.step("Reload and check the saved history", async () => {
      await page.reload();
      await expect(page.locator(".history .entry")).toHaveCount(3);
      await expect(entry(page, "Running 10 minutes late")).toHaveCount(0);
      await expect(entry(page, "Hi Priya").getByText("Flagged")).toBeVisible();
    });
  });
});

const testHistoryCopy = test.extend({
  mockCommand: async ({}, use) => {
    let attempt = 0;
    await use({
      reply(command, args) {
        if (command !== "copy_text") return;
        expect(args.text).toBe(
          "Hi Priya,\n\nThanks for the notes from yesterday. I will send the deck by Friday.",
        );
        return ++attempt === 1 ? { error: "Clipboard unavailable." } : { value: null };
      },
    });
  },
});

testHistoryCopy.describe("History clipboard", () => {
  testHistoryCopy(
    "keeps a dictation intact after a copy error and confirms a successful retry",
    async ({ page }) => {
      const row = entry(page, "Hi Priya");
      const copy = row.getByRole("button", { name: "Copy", exact: true });
      await copy.click();
      await expect(page.getByRole("alert")).toHaveText("Clipboard unavailable.");
      await expect(row.getByText(/Thanks for the notes from yesterday/)).toBeVisible();
      await copy.click();
      await expect(page.getByText("Copied", { exact: true })).toBeVisible();
    },
  );
});
