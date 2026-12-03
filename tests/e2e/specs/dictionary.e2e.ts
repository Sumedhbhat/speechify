import { $, $$, expect } from "@wdio/globals";
import { openPage, tryFormat, typeInto } from "../support/ui.ts";

const word = (term: string) =>
  $(`//li[contains(@class, "item")][.//strong[.=${JSON.stringify(term)}]]`);

describe("Dictionary", () => {
  before(async () => {
    await openPage("dictionary");
  });

  it("shows the seeded words and the open suggestion", async () => {
    await expect(word("Kubernetes")).toHaveText(expect.stringContaining("Added by you"));
    await expect(word("JSON").$(".heard")).toHaveText("jason");
    await expect(word("Postgres")).toHaveText(
      expect.stringContaining("You corrected this 2 times"),
    );
  });

  it("adds a word and a correction", async () => {
    await typeInto(".add-form input[placeholder='JSON']", "Tauri");
    await $("button=Add").click();
    await expect(word("Tauri")).toHaveText(expect.stringContaining("Added by you"));

    await $("button=Correct a misspelling").click();
    await typeInto(".add-form input[placeholder='jason']", "speech if eye");
    await typeInto(".add-form input[placeholder='JSON']", "Speechify");
    await $("button=Add").click();
    await expect(word("Speechify").$(".heard")).toHaveText("speech if eye");
  });

  it("dismisses a suggestion and deletes a word", async () => {
    await word("Postgres").$("button=Dismiss").click();
    await expect(word("Postgres")).not.toBeExisting();
    await expect($("h2=Suggested")).not.toBeExisting();

    await $('[aria-label="Delete Kubernetes"]').click();
    await expect(word("Kubernetes")).not.toBeExisting();
    await expect($$(".items .item")).toBeElementsArrayOfSize(3);
  });

  it("uses the dictionary when it types", async () => {
    await tryFormat("open the jason file in speech if eye");
    await expect($(".try-output")).toHaveText("Open the JSON file in Speechify.");
  });
});
