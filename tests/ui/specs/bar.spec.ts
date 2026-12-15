import { expect, test } from "@playwright/test";
import { openApp } from "./app.ts";

test("the bar appears with the live end of what is said and hides when the dictation ends", async ({
  page,
}) => {
  const app = await openApp(page, {
    path: "/bar.html",
    windowLabel: "bar",
    replayed: [{ _tag: "Ready" }],
  });
  const bar = page.getByLabel("Live text");
  await app.say({ _tag: "Heard", text: { committed: "Write the report ", tentative: "tomor" } });
  await expect(bar).toHaveText("Write the report tomor");
  await expect.poll(app.windowCalls).toContain("show");
  await app.say({ _tag: "Heard", text: { committed: "x".repeat(80), tentative: " and then" } });
  await expect(bar).toHaveText(`${"x".repeat(51)} and then`);
  await app.say({ _tag: "Finished", text: "Done." });
  await expect(bar).toHaveText("");
  await expect.poll(async () => (await app.windowCalls()).at(-1)).toBe("hide");
});
