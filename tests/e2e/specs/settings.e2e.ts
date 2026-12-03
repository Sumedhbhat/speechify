import { $, browser, expect } from "@wdio/globals";
import { field, openPage, tryFormat } from "../support/ui.ts";

describe("Settings", () => {
  it("switches the theme and keeps it after a restart", async () => {
    await openPage("settings");
    await browser.choose("Theme", "dark");
    await expect($("html")).toHaveAttribute("data-theme", "dark");

    await browser.restartApp();
    await expect($("html")).toHaveAttribute("data-theme", "dark");
    await openPage("settings");
    await expect(await field("Theme")).toHaveValue("dark");
  });

  it("spells the way the Spelling setting says", async () => {
    await tryFormat("i love the color of this organization");
    await expect($(".try-output")).toHaveText("I love the colour of this organisation.");

    await browser.choose("Spelling", "american");
    await tryFormat("i love the color of this organization");
    await expect($(".try-output")).toHaveText("I love the color of this organization.");
  });
});
