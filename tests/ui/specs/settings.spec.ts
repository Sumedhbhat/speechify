import { expect, test } from "@playwright/test";
import { openApp } from "./app.ts";

test("settings show what is saved and save each change", async ({ page }) => {
  const app = await openApp(page, {
    replayed: [
      { _tag: "SettingsChanged", settings: { cleanup: true, bar: false } },
      { _tag: "Ready" },
    ],
  });
  await page.getByRole("button", { name: "Settings" }).click();
  const cleanup = page.getByRole("checkbox", { name: /Clean up text/ });
  const bar = page.getByRole("checkbox", { name: /Show the bar/ });
  await expect(cleanup).toBeChecked();
  await expect(bar).not.toBeChecked();
  await cleanup.uncheck();
  await expect.poll(app.savedSettings).toEqual([{ cleanup: false, bar: false }]);
  await expect(cleanup).not.toBeChecked();
});

test("the bar stays hidden while it is switched off", async ({ page }) => {
  await page.setViewportSize({ width: 420, height: 64 });
  const app = await openApp(page, {
    path: "/bar.html",
    windowLabel: "bar",
    replayed: [
      { _tag: "SettingsChanged", settings: { cleanup: true, bar: false } },
      { _tag: "Ready" },
    ],
  });
  await app.say({ _tag: "Heard", text: { committed: "Quietly ", tentative: "now" } });
  await expect(page.getByLabel("Live text")).toHaveText("Quietly now");
  await expect.poll(async () => (await app.barRequests()).includes(true)).toBe(false);
});

test("the same text dictated twice shows up twice in history", async ({ page }) => {
  const app = await openApp(page, { replayed: [{ _tag: "Ready" }] });
  await page.getByRole("button", { name: "History" }).click();
  const items = page.getByRole("list", { name: "Dictations" }).getByRole("listitem");
  for (const count of [1, 2]) {
    await page.evaluate(() =>
      window.speechifyHistory.unshift({ text: "Same again.", at: Date.now(), words: 2 }),
    );
    await app.say({ _tag: "Finished", text: "Same again." });
    await expect(items).toHaveCount(count);
  }
});
