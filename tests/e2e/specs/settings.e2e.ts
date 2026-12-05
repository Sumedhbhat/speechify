import { expect, test } from "../support/test.ts";
import { openPage, tryFormat } from "../support/ui.ts";

test.describe("Settings", () => {
  test("switches the theme and keeps it after reopening", async ({ page }) => {
    await test.step("Choose the Dark theme", async () => {
      await openPage(page, "Settings");
      await page.getByLabel("Theme", { exact: true }).selectOption("dark");
      await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    });

    await test.step("Reload and check the saved theme", async () => {
      await page.reload();
      await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
      await openPage(page, "Settings");
      await expect(page.getByLabel("Theme", { exact: true })).toHaveValue("dark");
    });
  });

  test("uses the selected spelling in the Style preview", async ({ page }) => {
    await test.step("Preview the default spelling", async () => {
      await tryFormat(page, "i love the color of this organization");
      await expect(page.locator(".try-output")).toHaveText(
        "I love the colour of this organisation.",
      );
    });

    await test.step("Save American spelling and type another phrase", async () => {
      await page.getByLabel("Spelling", { exact: true }).selectOption("american");
      await expect(page.getByText("Saved", { exact: true })).toBeVisible();
      await page.getByLabel("You say").fill("the color of this organization is blue");
      await expect(page.locator(".try-output")).toHaveText(
        "The color of this organization is blue.",
      );
    });
  });
});

test.describe("Settings save errors", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "save_settings") return { error: "Could not write settings to disk." };
      },
    },
  });

  test("explains a rejected setting and restores the saved value", async ({ page }) => {
    await openPage(page, "Settings");
    const sounds = page.getByRole("switch", { name: "Play sounds" });
    await expect(sounds).not.toBeChecked();
    await sounds.click();
    await expect(
      page.getByText("Could not write settings to disk.", { exact: true }).first(),
    ).toBeVisible();
    await expect(sounds).not.toBeChecked();

    await page.reload();
    await openPage(page, "Settings");
    await expect(sounds).not.toBeChecked();
  });
});
