import { expect, test } from "../support/test.ts";
import { openPage } from "../support/ui.ts";

test.describe("Insights", () => {
  test("summarizes seeded dictations and where the words went", async ({ page }) => {
    await openPage(page, "Insights");
    const overview = page.locator(".stats.wide");
    await expect(overview.getByText("41", { exact: true })).toBeVisible();
    await expect(overview.getByText("4", { exact: true })).toBeVisible();
    await expect(page.getByText("Slack", { exact: true })).toBeVisible();
    await expect(page.getByText("Gmail", { exact: true })).toBeVisible();
    await expect(page.getByText("Nothing reviewed yet", { exact: true })).toBeVisible();
  });

  test("shows the empty state after the user clears their dictation history", async ({ page }) => {
    await page.getByRole("button", { name: "Clear history" }).click();
    await page.getByRole("button", { name: "Click again to delete everything" }).click();
    await expect(page.locator(".history .entry")).toHaveCount(0);

    await openPage(page, "Insights");
    await expect(page.getByText("Nothing to show yet", { exact: true })).toBeVisible();
  });
});
