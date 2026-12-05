import { expect, test } from "../support/test.ts";
import { emitDesktopEvent, entry, openPage, tryFormat, word } from "../support/ui.ts";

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

test.describe("Nightly review", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "teacher_status") {
          return { value: { running: false, last_run: null, report: null, waiting: 4 } };
        }
        if (command === "run_teacher") return { value: null };
      },
    },
  });

  test("saves the schedule and restores it after reopening", async ({ page }) => {
    await openPage(page, "Learning");
    const enabled = page.getByLabel("Review every night");
    const startTime = page.getByLabel("Start at");
    await expect(enabled).not.toBeChecked();
    await enabled.check();
    await startTime.selectOption("3");
    await expect(page.getByText("Saved", { exact: true }).last()).toBeVisible();

    await page.reload();
    await openPage(page, "Learning");
    await expect(enabled).toBeChecked();
    await expect(startTime).toHaveValue("3");
  });

  test("shows a failed review and makes Review now available again", async ({ page }) => {
    await openPage(page, "Learning");
    await expect(page.getByText("No report yet", { exact: true })).toBeVisible();
    const review = page.getByRole("button", { name: "Review now" });
    await review.click();
    await expect(page.getByRole("button", { name: "Reviewing…" })).toBeDisabled();
    const error = "The nightly review model could not be loaded.";
    await emitDesktopEvent(page, "teacher-finished", { report: null, error });
    await expect(page.getByText(error, { exact: true })).toBeVisible();
    await expect(review).toBeEnabled();
    await expect(page.getByText("No report yet", { exact: true })).toBeVisible();
  });
});
