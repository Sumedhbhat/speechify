import { deferred, expect, test } from "../support/test.ts";
import { deliverDesktopReply, openPage, waitForSavedSettings } from "../support/ui.ts";

test.describe("Style", () => {
  test("remembers the message tone, number format and clean-up level", async ({ page }) => {
    await openPage(page, "Style");
    const email = page.getByRole("group", { name: "Email", exact: true });
    const excited = email.getByRole("radio", { name: "Excited", exact: true });
    await excited.check();
    await expect(email.getByText("Hey Sam, I'll be there by six. Thanks so much!")).toBeVisible();
    const numbers = page.getByLabel("Large numbers");
    const cleanUp = page.getByLabel("Clean-up");
    await numbers.selectOption("international");
    const says = page.getByLabel("You say");
    await waitForSavedSettings(page, {
      styles: { email: "excited" },
      numbers: "international",
    });
    await says.fill("pay two lakh fifty thousand rupees");
    await expect(page.locator("output")).toContainText("250,000");
    await cleanUp.selectOption("none");
    await waitForSavedSettings(page, { rewrite: { level: "none" } });
    await says.fill("pay two lakh fifty thousand");
    await expect(page.locator("output")).toHaveText("pay two lakh fifty thousand");

    await page.reload();
    await openPage(page, "Style");
    await expect(excited).toBeChecked();
    await expect(numbers).toHaveValue("international");
    await expect(cleanUp).toHaveValue("none");
  });

  test("keeps a custom app rule after reopening and removes it on request", async ({ page }) => {
    await openPage(page, "Style");
    const appName = page.getByRole("textbox", { name: "App name contains" });
    const saveRules = page.getByRole("button", { name: "Save rules" });
    await expect(saveRules).toBeVisible();
    const originalRuleCount = await appName.count();
    await page.getByRole("button", { name: "Add rule" }).click();
    await appName.last().fill("Support Inbox");
    await page.getByLabel("Treat as").last().selectOption("email");
    await saveRules.click();
    await expect(page.getByText("Rules saved", { exact: true })).toBeVisible();

    await page.reload();
    await openPage(page, "Style");
    await expect(appName.last()).toHaveValue("Support Inbox");
    await expect(page.getByLabel("Treat as").last()).toHaveValue("email");
    await page.getByRole("button", { name: "Remove rule" }).last().click();
    await saveRules.click();
    await expect(page.getByText("Rules saved", { exact: true })).toBeVisible();

    await page.reload();
    await openPage(page, "Style");
    await expect(saveRules).toBeVisible();
    await expect(appName).toHaveCount(originalRuleCount);
  });
});

const delayedPreview = test.extend<{
  oldPreviews: {
    success: ReturnType<typeof deferred<{ value: string }>>;
    failure: ReturnType<typeof deferred<{ error: string }>>;
    started: string[];
  };
}>({
  oldPreviews: async ({}, use) => use({ success: deferred(), failure: deferred(), started: [] }),
  mockCommand: async ({ oldPreviews }, use) => {
    await use({
      reply(command, args) {
        if (command !== "try_format") return;
        if (args.text === "a slow successful preview") {
          oldPreviews.started.push(args.text);
          return oldPreviews.success.promise;
        }
        if (args.text === "a slow failed preview") {
          oldPreviews.started.push(args.text);
          return oldPreviews.failure.promise;
        }
      },
    });
  },
});

delayedPreview(
  "Style keeps the latest preview when older replies complete out of order",
  async ({ page, oldPreviews }) => {
    await openPage(page, "Style");
    const says = page.getByLabel("You say");
    const output = page.locator("output");
    await says.fill("a slow successful preview");
    await expect.poll(() => oldPreviews.started).toEqual(["a slow successful preview"]);
    await says.fill("a slow failed preview");
    await expect
      .poll(() => oldPreviews.started)
      .toEqual(["a slow successful preview", "a slow failed preview"]);
    await says.fill("open the jason file");
    await expect(output).toHaveText("Open the JSON file.");
    await deliverDesktopReply(
      page,
      "try_format",
      () => oldPreviews.success.resolve({ value: "Old result" }),
      "a slow successful preview",
    );
    await expect(output).toHaveText("Open the JSON file.");
    await deliverDesktopReply(
      page,
      "try_format",
      () => oldPreviews.failure.resolve({ error: "Old connection error" }),
      "a slow failed preview",
    );
    await expect(output).toHaveText("Open the JSON file.");
  },
);

test.describe("Style recovery", () => {
  test.use({
    mockCommand: {
      reply(command, args) {
        if (command === "save_settings") return { error: "Preferences are read-only." };
        if (command === "save_rules") return { error: "Rules are read-only." };
        if (command === "try_format" && args.app === "Unavailable app") {
          return { error: "Preview is temporarily unavailable." };
        }
      },
    },
  });

  test("restores the saved tone and retains a rule draft after rejected writes", async ({
    page,
  }) => {
    await openPage(page, "Style");
    const email = page.getByRole("group", { name: "Email", exact: true });
    const saved = email.getByRole("radio", { name: "Formal", exact: true });
    await expect(saved).toBeChecked();
    const another = email.getByRole("radio", { name: "Casual", exact: true });
    await another.click();
    await expect(page.getByRole("alert")).toHaveText("Preferences are read-only.");
    await expect(saved).toBeChecked();
    await expect(email.getByText("Hi Sam, I will be there by six. Thank you.")).toBeVisible();

    await page.getByRole("button", { name: "Add rule" }).click();
    const appName = page.getByRole("textbox", { name: "App name contains" }).last();
    await appName.fill("Support Inbox");
    await page.getByRole("button", { name: "Save rules" }).click();
    await expect(page.getByText("Rules are read-only.", { exact: true })).toBeVisible();
    await expect(appName).toHaveValue("Support Inbox");
  });

  test("shows a formatter failure and replaces it with the next successful preview", async ({
    page,
  }) => {
    await openPage(page, "Style");
    await page.getByLabel("You say").fill("open the jason file");
    const app = page.getByLabel("Into this app");
    await app.fill("Unavailable app");
    await expect(page.locator("output")).toHaveText("Preview is temporarily unavailable.");
    await app.fill("Slack");
    await expect(page.locator("output")).toHaveText(/Open the JSON file/i);
  });
});
