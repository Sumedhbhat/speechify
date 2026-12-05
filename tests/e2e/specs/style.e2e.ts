import { expect, test } from "../support/test.ts";
import { openPage } from "../support/ui.ts";

test.describe("Style", () => {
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
