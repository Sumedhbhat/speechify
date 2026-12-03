import { $, browser, expect } from "@wdio/globals";
import { once } from "node:events";
import { createServer } from "node:http";
import { field, openPage, tryFormat } from "../support/ui.ts";

const PROMPT = "Put the time first.\nReturn only the revised text.";
const SAID = "we can introduce the team at the meeting tomorrow";
const BUILT_IN = "We could introduce the team at the meeting tomorrow.";
const CUSTOM = "Tomorrow at the meeting, we can introduce the team.";

describe("Cleanup prompt", () => {
  it("switches the model prompt and keeps custom instructions after a restart", async () => {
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
      await openPage("models");
      const server = await field("Server");
      await server.setValue(`http://127.0.0.1:${address.port}/v1`);
      await (await field("Tidy text with a language model")).click();
      const prompt = await field("Custom cleanup prompt");
      await prompt.setValue(PROMPT);
      await (await field("Use a custom cleanup prompt")).click();
      await expect(prompt).toHaveValue(PROMPT);
      await tryFormat(SAID);
      await expect($(".try-output")).toHaveText(CUSTOM);

      await browser.restartApp();
      await openPage("models");
      const savedPrompt = await field("Custom cleanup prompt");
      await savedPrompt.scrollIntoView({ block: "center" });
      await expect(savedPrompt).toHaveValue(PROMPT);
      const toggle = await field("Use a custom cleanup prompt");
      await expect(toggle).toBeSelected();
      await toggle.click();
      await tryFormat(SAID);
      await expect($(".try-output")).toHaveText(BUILT_IN);
    } finally {
      model.closeAllConnections();
      model.close();
    }
  });
});
