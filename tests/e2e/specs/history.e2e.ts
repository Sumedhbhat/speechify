import { expect, test } from "../support/test.ts";
import { entry } from "../support/ui.ts";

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
