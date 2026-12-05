import type { Page } from "@playwright/test";
import { expect, test } from "../support/test.ts";
import { openPage, tryFormat } from "../support/ui.ts";

function snippet(page: Page, trigger: string) {
  return page.locator(".item").filter({ hasText: `“${trigger}”` });
}

test.describe("Snippets", () => {
  test.beforeEach(async ({ page }) => openPage(page, "Snippets"));

  test("shows the seeded snippet", async ({ page }) => {
    await expect(snippet(page, "my address").locator(".expansion")).toHaveText(
      "42 Lake View Road, Bengaluru 560001",
    );
  });

  test("adds, edits, deletes and expands snippets", async ({ page }) => {
    const expansion = page.getByLabel("Type this");
    await test.step("Add an email snippet", async () => {
      await page.getByLabel("When I say").fill("my email");
      await expansion.fill("me@example.com");
      await page.getByRole("button", { name: "Add snippet" }).click();
      await expect(snippet(page, "my email").locator(".expansion")).toHaveText("me@example.com");
    });

    await test.step("Edit the email snippet and delete the address snippet", async () => {
      await page.getByRole("button", { name: "Edit my email" }).click();
      await expect(page.getByRole("heading", { name: "Edit snippet" })).toBeVisible();
      await expansion.fill("hello@example.com");
      await page.getByRole("button", { name: "Save changes" }).click();
      await expect(snippet(page, "my email").locator(".expansion")).toHaveText("hello@example.com");

      await page.getByRole("button", { name: "Delete my address" }).click();
      await expect(snippet(page, "my address")).toHaveCount(0);
    });

    await test.step("Expand the edited snippet in the Style preview", async () => {
      await tryFormat(page, "send the invite to my email");
      await expect(page.locator(".try-output")).toHaveText("Send the invite to hello@example.com.");
    });
  });
});

const testNoteRetry = test.extend({
  mockCommand: async ({}, use) => {
    let offline = true;
    await use({
      reply(command) {
        if (command !== "save_note" || !offline) return;
        offline = false;
        return { error: "Could not write the note to disk." };
      },
    });
  },
});

testNoteRetry.describe("Notes save errors", () => {
  testNoteRetry(
    "keeps an unsaved edit and retries it when the note is reopened",
    async ({ page }) => {
      await openPage(page, "Notes");
      const body = page.getByRole("textbox", { name: "Note", exact: true });
      await expect(body).toHaveValue("Shipped the e2e tests. Next: release notes.");
      await body.fill("Keep this edit through the next retry.");
      await expect(page.getByText("Not saved yet: kept here and tried again")).toBeVisible();
      await expect(body).toHaveValue("Keep this edit through the next retry.");

      await openPage(page, "Home");
      await openPage(page, "Notes");
      await expect(body).toHaveValue("Keep this edit through the next retry.");
      await expect(page.getByText("Saved", { exact: true })).toBeVisible();

      await page.reload();
      await openPage(page, "Notes");
      await expect(body).toHaveValue("Keep this edit through the next retry.");
    },
  );
});

test.describe("Notes", () => {
  test.beforeEach(async ({ page }) => openPage(page, "Notes"));

  test("opens the seeded note", async ({ page }) => {
    await expect(page.getByLabel("Title", { exact: true })).toHaveValue("Standup");
    await expect(page.getByLabel("Note", { exact: true })).toHaveValue(
      "Shipped the e2e tests. Next: release notes.",
    );
  });

  test("asks for confirmation and keeps the note deleted after reopening", async ({ page }) => {
    await expect(page.getByLabel("Title", { exact: true })).toHaveValue("Standup");
    await page.getByRole("button", { name: "Delete", exact: true }).click();
    await expect(page.getByLabel("Title", { exact: true })).toHaveValue("Standup");
    await page.getByRole("button", { name: "Delete this note?" }).click();
    await expect(page.getByText("No notes yet", { exact: true })).toBeVisible();

    await page.reload();
    await openPage(page, "Notes");
    await expect(page.getByText("No notes yet", { exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: /Standup/ })).toHaveCount(0);
  });

  test("saves a new note as it is typed and restores it after reopening", async ({ page }) => {
    const title = page.getByLabel("Title", { exact: true });
    const body = page.getByLabel("Note", { exact: true });
    await test.step("Write a groceries note and wait for autosave", async () => {
      await page.getByRole("button", { name: "New note" }).click();
      await expect(page.locator(".note-state")).toHaveText("New note");
      await title.fill("Groceries");
      await body.fill("Milk, eggs and coffee");
      await expect(page.locator(".note-state")).toHaveText("Saved");
      await expect(page.locator(".note-link")).toHaveCount(2);
    });

    await test.step("Reload and open the saved groceries note", async () => {
      await page.reload();
      await openPage(page, "Notes");
      await page.locator(".note-link").filter({ hasText: "Groceries" }).click();
      await expect(body).toHaveValue("Milk, eggs and coffee");
    });
  });
});
