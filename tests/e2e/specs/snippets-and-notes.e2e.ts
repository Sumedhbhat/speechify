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
    await page.getByRole("button", { name: "Edit my address" }).click();
    await page.getByLabel("Type this").fill("Unsaved address");
    await page.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(page.getByRole("heading", { name: "New snippet" })).toBeVisible();
    await expect(page.getByLabel("Type this")).toBeEmpty();
    await expect(snippet(page, "my address")).toContainText("42 Lake View Road");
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

    await test.step("Delete the last snippet while editing it", async () => {
      await openPage(page, "Snippets");
      await page.getByRole("button", { name: "Edit my email" }).click();
      await expansion.fill("discard this draft");
      await page.getByRole("button", { name: "Delete my email" }).click();
      await expect(page.getByText("No snippets yet", { exact: true })).toBeVisible();
      await expect(page.getByRole("heading", { name: "New snippet", exact: true })).toBeVisible();
      await expect(expansion).toBeEmpty();
    });
  });
});

test.describe("Snippet write failures", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "save_snippet") return { error: "A snippet already uses that phrase." };
        if (command === "delete_snippet") return { error: "The snippet could not be deleted." };
      },
    },
  });

  test("keeps a rejected edit and preserves a snippet whose deletion failed", async ({ page }) => {
    await openPage(page, "Snippets");
    await page.getByRole("button", { name: "Edit my address" }).click();
    const phrase = page.getByLabel("When I say");
    await phrase.fill("my office");
    await page.getByRole("button", { name: "Save changes" }).click();
    await expect(page.getByRole("alert")).toHaveText("A snippet already uses that phrase.");
    await expect(phrase).toHaveValue("my office");
    await page.getByRole("button", { name: "Delete my address" }).click();
    await expect(page.getByText("The snippet could not be deleted.")).toBeVisible();
    await expect(snippet(page, "my address")).toContainText("42 Lake View Road");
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

    await page
      .getByRole("main")
      .getByRole("button", { name: "New note", exact: true })
      .last()
      .click();
    await expect(page.getByRole("textbox", { name: "Note", exact: true })).toBeFocused();
  });

  test("saves a new note as it is typed and restores it after reopening", async ({ page }) => {
    const title = page.getByLabel("Title", { exact: true });
    const body = page.getByLabel("Note", { exact: true });
    const list = page.getByRole("list", { name: "Notes", exact: true });
    await test.step("Write a groceries note and wait for autosave", async () => {
      await page.getByRole("button", { name: "New note" }).click();
      await expect(page.getByText("New note", { exact: true })).toBeVisible();
      await title.fill("Groceries");
      await body.fill("Milk, eggs and coffee");
      await expect(page.getByText("Saved", { exact: true })).toBeVisible();
      await expect(list.getByRole("button")).toHaveCount(2);
    });

    await test.step("Reload and open the saved groceries note", async () => {
      await page.reload();
      await openPage(page, "Notes");
      await list.getByRole("button", { name: /Groceries/ }).click();
      await expect(body).toHaveValue("Milk, eggs and coffee");
    });
  });
});

test.describe("Notes write failures", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "delete_note") return { error: "Could not delete the note." };
        if (command === "save_note") return { error: "Could not create the note." };
      },
    },
  });

  test("keeps the selected note open when deleting it or creating another fails", async ({
    page,
  }) => {
    await openPage(page, "Notes");
    const title = page.getByRole("textbox", { name: "Title" });
    await expect(title).toHaveValue("Standup");
    await page.getByRole("button", { name: "Delete", exact: true }).click();
    await page.getByRole("button", { name: "Delete this note?" }).click();
    await expect(page.getByRole("alert")).toHaveText("Could not delete the note.");
    await page.getByRole("button", { name: "New note" }).click();
    await expect(
      page.getByRole("alert").filter({ hasText: "Could not create the note." }),
    ).toBeVisible();
    await expect(title).toHaveValue("Standup");
    await expect(page.getByRole("list", { name: "Notes" }).getByRole("button")).toHaveCount(1);
  });
});
