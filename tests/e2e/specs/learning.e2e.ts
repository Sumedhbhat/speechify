import type { TeacherReport } from "../../../packages/ui/src/shared/api.ts";
import { expect, test } from "../support/test.ts";
import {
  addTestDictations,
  emitDesktopEvent,
  entry,
  openPage,
  tryFormat,
  waitForSavedSettings,
  word,
} from "../support/ui.ts";

test.describe("Learning", () => {
  test("learns a repeated name correction and uses it in the formatter", async ({ page }) => {
    await addTestDictations(page, [
      { text: "Ask sumit bat today." },
      { text: "Tell sumit bat it shipped." },
    ]);
    const corrected = page.getByRole("textbox", { name: "Corrected text" });
    const save = page.getByRole("button", { name: "Save", exact: true });
    await entry(page, "Ask sumit bat today.").getByRole("button", { name: "Edit" }).click();
    await corrected.fill("Ask Sumedh Bhat today.");
    await save.click();
    await expect(page.getByText("Correction saved", { exact: true })).toBeVisible();
    await entry(page, "Tell sumit bat it shipped.").getByRole("button", { name: "Edit" }).click();
    await corrected.fill("Tell Sumedh Bhat it shipped.");
    await save.click();
    await expect(page.getByText("Learned: sumit bat → Sumedh Bhat")).toBeVisible();
    await tryFormat(page, "send this to sumit bat");
    await expect(page.locator("output")).toHaveText("Send this to Sumedh Bhat.");
  });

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
      const corrected = entry(page, "fix to GitHub");
      await corrected.getByRole("button", { name: "Show details" }).click();
      await expect(corrected.getByText("Corrected", { exact: true })).toBeVisible();
      await expect(
        corrected
          .getByRole("definition")
          .filter({ hasText: "I pushed the fix to GitHub. Can you review it?" }),
      ).toBeVisible();
    });

    await test.step("Accept the suggested correction in Dictionary", async () => {
      await openPage(page, "Dictionary");
      await expect(suggestion).toContainText("You corrected this 1 time");
      await suggestion.getByRole("button", { name: "Accept" }).click();
      await expect(suggestion.getByText("Learned overnight", { exact: true })).toBeVisible();
      await expect(suggestion.getByRole("button", { name: "Accept" })).toHaveCount(0);
    });

    await test.step("Check that the Style preview uses GitHub", async () => {
      await tryFormat(page, "the code is on get hub");
      await expect(page.locator(".try-output")).toHaveText("The code is on GitHub.");
    });

    await test.step("Reload and check that the correction still applies", async () => {
      await page.reload();
      await openPage(page, "Dictionary");
      await expect(suggestion.getByText("Learned overnight", { exact: true })).toBeVisible();
      await tryFormat(page, "send it to get hub");
      await expect(page.locator(".try-output")).toHaveText("Send it to GitHub.");
    });
  });
});

const completedReport = {
  reviewed: 4,
  skipped: 0,
  average_wer: 0.25,
  learned: [{ from: "post gress", to: "Postgres" }],
  pending: 0,
  examples: 2,
} satisfies TeacherReport;

const testCompletedReview = test.extend<{ reviewState: { running: boolean; finished: boolean } }>({
  reviewState: async ({}, use) => use({ running: false, finished: false }),
  mockCommand: async ({ reviewState }, use) => {
    let exported = false;
    await use({
      reply(command) {
        switch (command) {
          case "teacher_status":
            return {
              value: reviewState.finished
                ? { running: false, last_run: 1_764_860_400, report: completedReport, waiting: 0 }
                : { running: reviewState.running, last_run: null, report: null, waiting: 4 },
            };
          case "run_teacher":
            reviewState.running = true;
            return { value: null };
          case "export_training":
            if (exported) return { value: "/Downloads/speechify-training.jsonl" };
            exported = true;
            return { error: "Could not export training data." };
        }
      },
    });
  },
});

testCompletedReview.describe("Review results", () => {
  testCompletedReview(
    "shows learned corrections when a review finishes and confirms the training export",
    async ({ page, reviewState }) => {
      await openPage(page, "Learning");
      await expect(page.getByText("4 dictations waiting.", { exact: false })).toBeVisible();
      await page.getByRole("button", { name: "Review now" }).click();
      await expect(page.getByRole("button", { name: "Reviewing…" })).toBeDisabled();
      await expect.poll(() => reviewState.running).toBe(true);
      await openPage(page, "Home");
      await openPage(page, "Learning");
      await expect(page.getByRole("button", { name: "Reviewing…" })).toBeDisabled();
      reviewState.finished = true;
      await emitDesktopEvent(page, "teacher-finished", { error: "", report: completedReport });
      await expect(page.getByText("Review finished: 4 dictations checked")).toBeVisible();
      await expect(page.getByText("75%", { exact: true })).toBeVisible();
      await expect(page.getByText("post gress → Postgres")).toBeVisible();
      const exportButton = page.getByRole("button", { name: "Export training data" });
      await exportButton.click();
      await expect(page.getByRole("alert")).toHaveText("Could not export training data.");
      await exportButton.click();
      await expect(page.getByText("/Downloads/speechify-training.jsonl")).toBeVisible();
    },
  );
});

const testNightlyReview = test.extend<{ reviewRequest: { started: boolean } }>({
  reviewRequest: async ({}, use) => use({ started: false }),
  mockCommand: async ({ reviewRequest }, use) => {
    await use({
      reply(command) {
        if (command === "teacher_status") {
          return { value: { running: false, last_run: null, report: null, waiting: 4 } };
        }
        if (command === "run_teacher") {
          reviewRequest.started = true;
          return { value: null };
        }
      },
    });
  },
});

testNightlyReview.describe("Nightly review", () => {
  testNightlyReview("saves the schedule and restores it after reopening", async ({ page }) => {
    await openPage(page, "Learning");
    const enabled = page.getByLabel("Review every night");
    const startTime = page.getByLabel("Start at");
    await expect(enabled).not.toBeChecked();
    await enabled.check();
    await startTime.selectOption("3");
    const model = page.getByLabel("Teacher language model");
    const threshold = page.getByLabel("Learn a correction after");
    await model.fill("larger-review-model");
    await model.press("Tab");
    await threshold.fill("3");
    await threshold.press("Tab");
    await waitForSavedSettings(page, {
      teacher: { enabled: true, hour: 3, rewrite_model: "larger-review-model", learn_after: 3 },
    });

    await page.reload();
    await openPage(page, "Learning");
    await expect(enabled).toBeChecked();
    await expect(startTime).toHaveValue("3");
    await expect(model).toHaveValue("larger-review-model");
    await expect(threshold).toHaveValue("3");
  });

  testNightlyReview(
    "shows a failed review and makes Review now available again",
    async ({ page, reviewRequest }) => {
      await openPage(page, "Learning");
      await expect(page.getByText("No report yet", { exact: true })).toBeVisible();
      const review = page.getByRole("button", { name: "Review now" });
      await review.click();
      await expect.poll(() => reviewRequest.started).toBe(true);
      await expect(page.getByRole("button", { name: "Reviewing…" })).toBeDisabled();
      const error = "The nightly review model could not be loaded.";
      await emitDesktopEvent(page, "teacher-finished", { report: null, error });
      await expect(page.getByText(error, { exact: true })).toBeVisible();
      await expect(review).toBeEnabled();
      await expect(page.getByText("No report yet", { exact: true })).toBeVisible();
    },
  );
});

test.describe("Nightly review startup", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "teacher_status") {
          return { value: { running: false, last_run: null, report: null, waiting: 4 } };
        }
        if (command === "run_teacher")
          return { error: "Finish dictating before starting a review." };
      },
    },
  });

  test("keeps the queued dictations and re-enables review when startup is refused", async ({
    page,
  }) => {
    await openPage(page, "Learning");
    const review = page.getByRole("button", { name: "Review now" });
    await review.click();
    await expect(page.getByRole("alert")).toHaveText("Finish dictating before starting a review.");
    await expect(review).toBeEnabled();
    await expect(page.getByText(/4 dictations waiting/)).toBeVisible();
  });
});
