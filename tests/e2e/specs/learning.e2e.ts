import { expect, test } from "../support/test.ts";
import { entry, openPage, tryFormat, word } from "../support/ui.ts";

test.describe("Learning", () => {
  test("learns a History correction and keeps it after reopening", async ({ page }) => {
    const suggestion = word(page, "GitHub").filter({
      has: page.getByText("get hub", { exact: true }),
    });

    await test.step("Correct ‘get hub’ to ‘GitHub’ in History", async () => {
      await entry(page, "get hub").getByRole("button", { name: "Edit" }).click();
      await page
        .getByLabel("Corrected text")
        .fill("I pushed the fix to GitHub. Can you review it?");
      await page.getByRole("button", { name: "Save", exact: true }).click();
      await expect(page.getByText("Correction saved", { exact: true })).toBeVisible();
      await expect(entry(page, "fix to GitHub")).toBeVisible();
    });

    await test.step("Accept the suggested correction in Dictionary", async () => {
      await openPage(page, "Dictionary");
      await expect(suggestion).toContainText("You corrected this 1 time");
      await suggestion.getByRole("button", { name: "Accept" }).click();
      await expect(suggestion.locator(".badge")).toBeVisible();
      await expect(suggestion.getByRole("button", { name: "Accept" })).toHaveCount(0);
    });

    await test.step("Check that the Style preview uses GitHub", async () => {
      await tryFormat(page, "the code is on get hub");
      await expect(page.locator(".try-output")).toHaveText("The code is on GitHub.");
    });

    await test.step("Reload and check that the correction still applies", async () => {
      await page.reload();
      await openPage(page, "Dictionary");
      await expect(suggestion.locator(".badge")).toBeVisible();
      await tryFormat(page, "send it to get hub");
      await expect(page.locator(".try-output")).toHaveText("Send it to GitHub.");
    });
  });
});
