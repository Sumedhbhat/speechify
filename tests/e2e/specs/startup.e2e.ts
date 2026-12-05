import { deferred, expect, test } from "../support/test.ts";
import { deliverDesktopReply, openPage } from "../support/ui.ts";

const interruptedStartup = test.extend({
  mockCommand: async ({}, use) => {
    let settingsOffline = true;
    await use({
      reply(command) {
        if (command === "get_settings" && settingsOffline) {
          settingsOffline = false;
          return { error: "Could not open your preferences." };
        }
      },
    });
  },
});

interruptedStartup(
  "Startup restores Home when the user retries a failed load",
  async ({ page }) => {
    await expect(page.getByText("This page did not load", { exact: true })).toBeVisible();
    await expect(page.getByRole("alert")).toHaveText("Could not open your preferences.");
    await page.getByRole("button", { name: "Try again" }).click();
    await expect(page.getByRole("heading", { name: "History" })).toBeVisible();
    await page.getByRole("button", { name: "Choose a model" }).click();
    await expect(page.getByRole("heading", { name: "Models", exact: true })).toBeVisible();
  },
);

const interruptedPage = test.extend({
  mockCommand: async ({}, use) => {
    await use({
      reply(command) {
        if (command === "models") return { error: "Could not read the model list." };
        if (command === "dictionary") return { error: { code: "LOCKED" } };
      },
    });
  },
});

interruptedPage(
  "Startup shows the model-list error and keeps library pages usable",
  async ({ page }) => {
    await expect(page.getByRole("complementary").getByRole("status")).toHaveText(
      "Could not read the model list.",
    );
    await expect(page.getByText(/^Version /)).toBeVisible();
    await openPage(page, "Dictionary");
    await expect(page.getByText("Something went wrong.", { exact: true })).toBeVisible();
    await openPage(page, "Notes");
    await expect(page.getByRole("textbox", { name: "Title" })).toHaveValue("Standup");
  },
);

const delayedDictionary = test.extend<{
  pendingDictionary: {
    requested: Promise<void>;
    markRequested: () => void;
    reject: () => void;
    reply: Promise<{ error: string }>;
  };
}>({
  pendingDictionary: async ({}, use) => {
    const requested = deferred<void>();
    const reply = deferred<{ error: string }>();
    await use({
      requested: requested.promise,
      reject: () => reply.resolve({ error: "Could not load the dictionary." }),
      markRequested: requested.resolve,
      reply: reply.promise,
    });
  },
  mockCommand: async ({ pendingDictionary }, use) => {
    await use({
      reply(command) {
        if (command !== "dictionary") return;
        pendingDictionary.markRequested();
        return pendingDictionary.reply;
      },
    });
  },
});

delayedDictionary(
  "Navigation keeps the new page when the previous page fails late",
  async ({ page, pendingDictionary }) => {
    await openPage(page, "Dictionary");
    await pendingDictionary.requested;
    await openPage(page, "Notes");
    const noteTitle = page.getByRole("textbox", { name: "Title" });
    await expect(noteTitle).toHaveValue("Standup");
    await deliverDesktopReply(page, "dictionary", pendingDictionary.reject);
    await expect(noteTitle).toHaveValue("Standup");
    await expect(page.getByText("This page did not load", { exact: true })).toHaveCount(0);
  },
);
