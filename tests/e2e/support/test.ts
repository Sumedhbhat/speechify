import { expect, test as base } from "@playwright/test";
import { execFile } from "node:child_process";
import { rmSync } from "node:fs";
import { resolve } from "node:path";
import { promisify } from "node:util";
import type { Status } from "../../../packages/ui/src/shared/api.ts";

export { expect };

export function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((finish) => (resolve = finish));
  return { promise, resolve };
}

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

type Reply = { value: unknown } | { error: unknown };
interface CommandMock {
  reply(
    command: string,
    args: Record<string, unknown>,
  ): Reply | Promise<Reply | undefined> | undefined;
}

export const test = base.extend<{
  entryPoint: "/" | "/bar.html";
  mockCommand: CommandMock;
  libraryDir: string;
}>({
  entryPoint: ["/", { option: true }],
  mockCommand: [{ reply: () => undefined }, { option: true }],
  libraryDir: async ({}, use, testInfo) => use(testInfo.outputPath("library")),
  page: async ({ page, entryPoint, mockCommand, libraryDir }, use) => {
    const failures: string[] = [];
    let acceptingCommands = true;
    let pending = Promise.resolve();
    const mocks = new Set<Promise<unknown>>();
    const port = process.env.SPEECHIFY_TEST_PORT;
    if (!port) throw new Error("Playwright did not receive the Speechify test server port.");

    page.on("pageerror", (error) => failures.push(error.message));
    try {
      await execute(backend, [libraryDir, fixture], { timeout: 10_000 });
      await page
        .context()
        .exposeFunction(
          "invokeSpeechifyTest",
          async (command: string, args: Record<string, unknown> = {}) => {
            if (!acceptingCommands) throw new Error("The test library is closed.");
            let mocked: Reply | undefined;
            const reply = Promise.resolve().then(() => mockCommand.reply(command, args));
            mocks.add(reply);
            try {
              mocked = await reply;
            } catch (error) {
              failures.push(
                `${command}: ${error instanceof Error ? error.message : String(error)}`,
              );
              throw error;
            } finally {
              mocks.delete(reply);
            }
            if (mocked) return mocked;
            if (!acceptingCommands) throw new Error("The test library is closed.");
            const result = pending.then(async () => {
              const request = Object.keys(args).length ? { command, args } : { command };
              const { stdout } = await execute(
                backend,
                ["invoke", libraryDir, JSON.stringify(request)],
                { timeout: 10_000, maxBuffer: 8 * 1024 * 1024 },
              );
              const parsed: Reply = JSON.parse(stdout);
              if ("error" in parsed) failures.push(`${command}: ${String(parsed.error)}`);
              if (command === "dictation_audio" && "value" in parsed) {
                const bytes = parsed.value as number[] | null;
                return {
                  value: bytes
                    ? `data:audio/wav;base64,${Buffer.from(bytes).toString("base64")}`
                    : "",
                };
              }
              return parsed;
            });
            pending = result.then(
              () => {},
              (error: Error) => {
                failures.push(`${command}: ${error.message}`);
              },
            );
            return result;
          },
        );
      await page.goto(`http://127.0.0.1:${port}${entryPoint}`);
      // Vite imports the instrumented entry point asynchronously after navigation.
      const ready =
        entryPoint === "/bar.html"
          ? page.getByRole("button", { name: "Click to dictate" })
          : page.getByRole("navigation", { name: "Pages" });
      await ready.waitFor({ state: "visible", timeout: 20_000 });
      await use(page);
    } finally {
      acceptingCommands = false;
      await Promise.allSettled(mocks);
      await pending;
      rmSync(libraryDir, { recursive: true, force: true });
      expect(failures, "Speechify page and command errors").toEqual([]);
    }
  },
});
