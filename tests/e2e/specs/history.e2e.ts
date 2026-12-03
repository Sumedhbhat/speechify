import { $, $$, browser, expect } from "@wdio/globals";
import { entry, typeInto } from "../support/ui.ts";

describe("History", () => {
  it("shows the seeded dictations with their apps and flags", async () => {
    await expect($$(".history .entry")).toBeElementsArrayOfSize(4);
    await expect($(".stats")).toHaveText(expect.stringContaining("Words this week"));
    await expect(entry("get hub").$(".entry-app")).toHaveText("Slack");
    await expect(entry("user count").$(".chip.warn")).toHaveText("Flagged");
  });

  it("finds dictations by what was said", async () => {
    await typeInto(".history .search", "Priya");
    await expect($$(".history .entry")).toBeElementsArrayOfSize(1);
    await expect($(".history .entry-text")).toHaveText(expect.stringContaining("Hi Priya"));

    await typeInto(".history .search", "zebra crossing");
    await expect($(".history .empty-title")).toHaveText("Nothing matches");

    await $(".history .search").clearValue();
    await expect($$(".history .entry")).toBeElementsArrayOfSize(4);
  });

  it("shows what the recogniser heard next to what was typed", async () => {
    await entry("get hub").$('[data-action="details"]').click();
    const detail = entry("get hub").$("dl.detail");
    await expect(detail).toHaveText(
      expect.stringContaining("i pushed the fix to get hub can you review it"),
    );
    await expect(detail).toHaveText(expect.stringContaining("Typed into the app"));
  });

  it("keeps flags and deletions after a restart", async () => {
    await entry("Hi Priya").$('[data-action="flag"]').click();
    await expect(entry("Hi Priya").$(".chip.warn")).toHaveText("Flagged");
    await entry("Running 10 minutes late").$('[data-action="delete"]').click();
    await expect($$(".history .entry")).toBeElementsArrayOfSize(3);

    await browser.restartApp();

    await expect($$(".history .entry")).toBeElementsArrayOfSize(3);
    await expect(entry("Running 10 minutes late")).not.toBeExisting();
    await expect(entry("Hi Priya").$(".chip.warn")).toHaveText("Flagged");
  });
});
