import { expect, test } from "../support/test.ts";
import { entry, openPage } from "../support/ui.ts";

test.describe("Insights", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "teacher_status") {
          return { value: { running: false, last_run: null, report: null, waiting: 4 } };
        }
      },
    },
  });
  test("summarizes seeded dictations and where the words went", async ({ page }) => {
    await openPage(page, "Insights");
    const overview = page.locator(".stats.wide");
    await expect(overview.getByText("41", { exact: true })).toBeVisible();
    await expect(overview.getByText("4", { exact: true })).toBeVisible();
    const slack = page
      .getByRole("listitem")
      .filter({ has: page.getByText("Slack", { exact: true }) });
    const gmail = page
      .getByRole("listitem")
      .filter({ has: page.getByText("Gmail", { exact: true }) });
    await expect(slack.getByText("11 words", { exact: true })).toBeVisible();
    await expect(gmail.getByText("15 words", { exact: true })).toBeVisible();
    await expect(page.getByText("Nothing reviewed yet", { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Open Learning" }).click();
    await expect(page.getByRole("button", { name: "Review now" })).toBeVisible();
  });

  test("shows the empty state after the user clears their dictation history", async ({ page }) => {
    await page.getByRole("button", { name: "Clear history" }).click();
    await page.getByRole("button", { name: "Click again to delete everything" }).click();
    await expect(page.locator(".history .entry")).toHaveCount(0);

    await openPage(page, "Insights");
    await expect(page.getByText("Nothing to show yet", { exact: true })).toBeVisible();
  });
});

test("Insights calculates agreement from a review saved in the library", async ({ page }) => {
  const reviewed = await page.evaluate(async () => {
    const result = await window.invokeSpeechifyTest("history", {
      search: "get hub",
      limit: 1,
      offset: 0,
    });
    if ("error" in result) throw new Error(result.error);
    return window.invokeSpeechifyTest("record_test_review", {
      id: result.value[0]!.id,
      heard: "i pushed the fix to git hub can you review it",
      written: "I pushed the fix to GitHub. Can you review it?",
      word_error_rate: 0.25,
    });
  });
  expect(reviewed).toEqual({ value: null });
  await openPage(page, "Insights");
  await expect(page.getByText("75%", { exact: true })).toBeVisible();
  await expect(page.getByText(/from 1 reviewed dictation/)).toBeVisible();
  await openPage(page, "Home");
  const row = entry(page, "get hub");
  await row.getByRole("button", { name: "Show details" }).click();
  await expect(row.getByText("Teacher's version", { exact: true })).toBeVisible();
  await expect(
    row.getByText("I pushed the fix to GitHub. Can you review it?", { exact: true }),
  ).toBeVisible();
});
