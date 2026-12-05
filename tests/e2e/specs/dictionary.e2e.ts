import { expect, test } from "../support/test.ts";
import { openPage, tryFormat, word } from "../support/ui.ts";

test.describe("Dictionary", () => {
  test.beforeEach(async ({ page }) => openPage(page, "Dictionary"));

  test("shows the seeded words and the open suggestion", async ({ page }) => {
    await expect(word(page, "Kubernetes")).toContainText("Added by you");
    await expect(word(page, "JSON").locator(".heard")).toHaveText("jason");
    await expect(word(page, "Postgres")).toContainText("You corrected this 2 times");
  });

  test("adds a word and a correction", async ({ page }) => {
    await test.step("Add Tauri as a word", async () => {
      await page.getByLabel("Word or name").fill("Tauri");
      await page.getByRole("button", { name: "Add", exact: true }).click();
      await expect(word(page, "Tauri")).toContainText("Added by you");
    });
    await test.step("Add a correction for Speechify", async () => {
      await page.getByRole("button", { name: "Correct a misspelling" }).click();
      await page.getByLabel("Speechify hears").fill("speech if eye");
      await page.getByLabel("Write it as").fill("Speechify");
      await page.getByRole("button", { name: "Add", exact: true }).click();
      await expect(word(page, "Speechify").locator(".heard")).toHaveText("speech if eye");
      await page.getByRole("button", { name: "Add a word" }).click();
      await expect(page.getByLabel("Speechify hears")).toBeHidden();
      await expect(page.getByLabel("Word or name")).toBeVisible();
    });
    await test.step("Check that the Style preview uses the dictionary", async () => {
      await tryFormat(page, "open the jason file in speech if eye");
      await expect(page.locator(".try-output")).toHaveText("Open the JSON file in Speechify.");
    });
  });

  test("dismisses a suggestion and deletes a word", async ({ page }) => {
    await word(page, "Postgres").getByRole("button", { name: "Dismiss" }).click();
    await expect(word(page, "Postgres")).toHaveCount(0);
    await expect(page.getByRole("heading", { name: "Suggested" })).toHaveCount(0);

    await page.getByRole("button", { name: "Delete Kubernetes" }).click();
    await expect(word(page, "Kubernetes")).toHaveCount(0);
    await expect(page.locator(".items .item")).toHaveCount(1);

    await page.getByRole("button", { name: "Delete JSON", exact: true }).click();
    await expect(page.getByText("No words yet", { exact: true })).toBeVisible();
    await page.getByLabel("Word or name").fill("   ");
    await page.getByRole("button", { name: "Add", exact: true }).click();
    await expect(page.getByText("No words yet", { exact: true })).toBeVisible();
    await expect(page.getByRole("alert")).toHaveCount(0);
  });
});

test.describe("Dictionary write failures", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "add_word" || command === "remove_word") {
          return { error: "The dictionary is read-only." };
        }
      },
    },
  });

  test("keeps the new word in the form and the existing word in the list", async ({ page }) => {
    await openPage(page, "Dictionary");
    const input = page.getByLabel("Word or name");
    await input.fill("Bengaluru");
    await page.getByRole("button", { name: "Add", exact: true }).click();
    await expect(page.getByRole("alert")).toHaveText("The dictionary is read-only.");
    await expect(input).toHaveValue("Bengaluru");
    await expect(word(page, "Bengaluru")).toHaveCount(0);

    await page.getByRole("button", { name: "Delete Kubernetes" }).click();
    await expect(page.getByRole("alert")).toHaveCount(2);
    await expect(word(page, "Kubernetes")).toBeVisible();
  });
});
