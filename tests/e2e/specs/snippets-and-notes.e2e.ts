import { $, $$, browser, expect } from "@wdio/globals";
import { openPage, tryFormat, typeInto } from "../support/ui.ts";

const snippet = (trigger: string) =>
  $(`//li[contains(@class, "item")][.//strong[.=${JSON.stringify(`“${trigger}”`)}]]`);

describe("Snippets", () => {
  before(async () => {
    await openPage("snippets");
  });

  it("shows the seeded snippet", async () => {
    await expect(snippet("my address").$(".expansion")).toHaveText(
      "42 Lake View Road, Bengaluru 560001",
    );
  });

  it("adds, edits and deletes a snippet", async () => {
    await typeInto("#snippet-trigger", "my email");
    await typeInto("#snippet-expansion", "me@example.com");
    await $("button=Add snippet").click();
    await expect(snippet("my email").$(".expansion")).toHaveText("me@example.com");

    await $('[aria-label="Edit my email"]').click();
    await expect($("h2=Edit snippet")).toBeDisplayed();
    await typeInto("#snippet-expansion", "hello@example.com");
    await $("button=Save changes").click();
    await expect(snippet("my email").$(".expansion")).toHaveText("hello@example.com");

    await $('[aria-label="Delete my address"]').click();
    await expect(snippet("my address")).not.toBeExisting();
  });

  it("expands a snippet when it types", async () => {
    await tryFormat("send the invite to my email");
    await expect($(".try-output")).toHaveText("Send the invite to hello@example.com.");
  });
});

describe("Notes", () => {
  before(async () => {
    await openPage("notes");
  });

  it("opens the seeded note", async () => {
    await expect($(".note-title")).toHaveValue("Standup");
    await expect($(".note-body")).toHaveValue("Shipped the e2e tests. Next: release notes.");
  });

  it("saves a new note as it is typed, across a restart", async () => {
    await $('[aria-label="New note"]').click();
    await typeInto(".note-title", "Groceries");
    await typeInto(".note-body", "Milk, eggs and coffee");
    await expect($(".note-state")).toHaveText("Saved");
    await expect($$(".note-link")).toBeElementsArrayOfSize(2);

    await browser.restartApp();
    await openPage("notes");
    await $(`//button[contains(@class, "note-link")][.//span[.="Groceries"]]`).click();
    await expect($(".note-body")).toHaveValue("Milk, eggs and coffee");
  });
});
