import { $, browser, expect } from "@wdio/globals";
import { entry, openPage, tryFormat, typeInto } from "../support/ui.ts";

const correction = (heard: string, term: string) =>
  $(
    `//li[contains(@class, "item")][.//span[@class="heard"][.=${JSON.stringify(heard)}]][.//strong[.=${JSON.stringify(term)}]]`,
  );

describe("Learning from a correction", () => {
  it("saves a correction made in History", async () => {
    await entry("get hub").$('[data-action="edit"]').click();
    await typeInto("textarea.entry-edit", "I pushed the fix to GitHub. Can you review it?");
    await $("button=Save").click();
    await expect($(".toast")).toHaveText("Correction saved");
    await expect(entry("fix to GitHub")).toBeDisplayed();
  });

  it("suggests the correction in the Dictionary", async () => {
    await openPage("dictionary");
    const suggestion = correction("get hub", "GitHub");
    await expect(suggestion).toHaveText(expect.stringContaining("You corrected this 1 time"));
    await suggestion.$("button=Accept").click();
    const accepted = correction("get hub", "GitHub");
    await expect(accepted.$(".badge")).toBeDisplayed();
    await expect(accepted.$("button=Accept")).not.toBeExisting();
  });

  it("types the corrected spelling from then on", async () => {
    await tryFormat("the code is on get hub");
    await expect($(".try-output")).toHaveText("The code is on GitHub.");
  });

  it("still knows the correction after a restart", async () => {
    await browser.restartApp();
    await openPage("dictionary");
    await expect(correction("get hub", "GitHub").$(".badge")).toBeDisplayed();
    await tryFormat("send it to get hub");
    await expect($(".try-output")).toHaveText("Send it to GitHub.");
  });
});
