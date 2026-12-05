import { expect, test as base } from "@playwright/test";
import { execFile } from "node:child_process";
import { rmSync } from "node:fs";
import { resolve } from "node:path";
import { promisify } from "node:util";
import type { Status } from "../../../packages/ui/src/shared/api.ts";

export { expect };

export function desktopStatus(changes: Partial<Status>): Status {
  return {
    version: "0.1.0",
    platform: "linux",
    wayland: false,
    shortcuts: true,
    updates: false,
    speech_ready: true,
    speech_device: "CPU",
    speech_error: "",
    rewrite_reachable: false,
    rewrite_models: [],
    microphones: [],
    ...changes,
  };
}

const execute = promisify(execFile);
const root = resolve(import.meta.dirname, "../../..");
const target = resolve(root, process.env.CARGO_TARGET_DIR || "target");
const backend = resolve(target, "debug", process.platform === "win32" ? "seed.exe" : "seed");
const fixture = resolve(import.meta.dirname, "../fixtures/library.json");

type Reply = { value: unknown } | { error: string };
interface CommandMock {
  reply(command: string, args: Record<string, unknown>): Reply | undefined;
}

export const test = base.extend<{ entryPoint: "/" | "/bar.html"; mockCommand: CommandMock }>({
  entryPoint: ["/", { option: true }],
  mockCommand: [{ reply: () => undefined }, { option: true }],
  page: async ({ page, entryPoint, mockCommand }, use, testInfo) => {
    const data = testInfo.outputPath("library");
    const failures: string[] = [];
    let acceptingCommands = true;
    let pending = Promise.resolve();
    const port = process.env.SPEECHIFY_TEST_PORT;
    if (!port) throw new Error("Playwright did not receive the Speechify test server port.");

    page.on("pageerror", (error) => failures.push(error.message));
    try {
      await execute(backend, [data, fixture], { timeout: 10_000 });
      await page
        .context()
        .exposeFunction(
          "invokeSpeechifyTest",
          (command: string, args: Record<string, unknown> = {}) => {
            if (!acceptingCommands) throw new Error("The test library is closed.");
            const mocked = mockCommand.reply(command, args);
            if (mocked) return mocked;
            const reply = pending.then(async () => {
              const request = Object.keys(args).length ? { command, args } : { command };
              const { stdout } = await execute(backend, ["invoke", data, JSON.stringify(request)], {
                timeout: 10_000,
              });
              const result: Reply = JSON.parse(stdout);
              if ("error" in result) failures.push(`${command}: ${result.error}`);
              return result;
            });
            pending = reply.then(
              () => {},
              (error: Error) => {
                failures.push(`${command}: ${error.message}`);
              },
            );
            return reply;
          },
        );
      await page.goto(`http://127.0.0.1:${port}${entryPoint}`);
      await use(page);
    } finally {
      acceptingCommands = false;
      await pending;
      rmSync(data, { recursive: true, force: true });
      expect(failures, "Speechify page and command errors").toEqual([]);
    }
  },
});
