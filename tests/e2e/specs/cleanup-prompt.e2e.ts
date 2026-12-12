import { once } from "node:events";
import { createServer } from "node:http";
import { expect, test } from "../support/test.ts";
import { openPage, tryFormat, waitForSavedSettings } from "../support/ui.ts";

const PROMPT = "Put the time first.\nReturn only the revised text.";
const SAID = "we can introduce the team at the meeting tomorrow";
const BUILT_IN = "We could introduce the team at the meeting tomorrow.";
const CUSTOM = "Tomorrow at the meeting, we can introduce the team.";

test.use({
  mockCommand: {
    reply(command) {
      if (command === "rewrite_status") return { value: { reachable: true, models: [] } };
    },
  },
});

test("switches the cleanup prompt and keeps custom instructions after a reload", async ({
  page,
}) => {
  const model = createServer(async (request, response) => {
    response.setHeader("Content-Type", "application/json");
    if (request.url === "/v1/chat/completions") {
      const chunks = [];
      for await (const chunk of request) chunks.push(chunk);
      const { messages } = JSON.parse(Buffer.concat(chunks).toString()) as {
        messages: { role: string; content: string }[];
      };
      const system = messages.find((message) => message.role === "system")?.content;
      const input = messages.find((message) => message.role === "user")?.content;
      const content = !input?.includes(SAID)
        ? ""
        : system?.startsWith(`${PROMPT}\n\n`)
          ? CUSTOM
          : system?.includes("Rules:")
            ? BUILT_IN
            : "";
      response.end(JSON.stringify({ choices: [{ message: { content } }] }));
    } else {
      response.end(JSON.stringify({ data: [] }));
    }
  });
  model.listen(0, "127.0.0.1");
  try {
    await once(model, "listening");
    const address = model.address();
    if (!address || typeof address === "string") throw new Error("Test model has no port");
    const url = `http://127.0.0.1:${address.port}/v1`;
    const prompt = page.getByLabel("Custom cleanup prompt", { exact: true });
    const toggle = page.getByRole("switch", { name: "Use a custom cleanup prompt" });
    await test.step("Use the custom instructions in the Style preview", async () => {
      await openPage(page, "Models");
      await page.getByLabel("Server", { exact: true }).fill(url);
      await page.getByRole("switch", { name: "Tidy text with a language model" }).check();
      await prompt.fill(PROMPT);
      await toggle.check();
      await waitForSavedSettings(page, {
        rewrite: { url, enabled: true, custom_prompt: PROMPT, use_custom_prompt: true },
      });
      await tryFormat(page, SAID);
      await expect(page.locator(".try-output")).toHaveText(CUSTOM);
    });
    await test.step("Reload and switch back to the built-in prompt without losing the text", async () => {
      await page.reload();
      await openPage(page, "Models");
      await expect(prompt).toHaveValue(PROMPT);
      await expect(toggle).toBeChecked();
      await toggle.uncheck();
      await waitForSavedSettings(page, {
        rewrite: { use_custom_prompt: false, custom_prompt: PROMPT },
      });
      await tryFormat(page, SAID);
      await expect(page.locator(".try-output")).toHaveText(BUILT_IN);
    });
  } finally {
    model.closeAllConnections();
    model.close();
  }
});
