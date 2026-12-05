import { deferred, desktopStatus, expect, test } from "../support/test.ts";
import { emitDesktopEvent, openPage, waitForSavedSettings } from "../support/ui.ts";

const parakeetId = "parakeet-unified-en-0.6b";

const testDownload = test.extend<{ modelRequests: { command: string; id: unknown }[] }>({
  modelRequests: async ({}, use) => use([]),
  mockCommand: async ({ modelRequests }, use) => {
    await use({
      reply(command, args) {
        if (command === "download_model" || command === "cancel_download") {
          modelRequests.push({ command, id: args.id });
          return { value: null };
        }
        if (command === "rewrite_status") return { value: { reachable: false, models: [] } };
      },
    });
  },
});

testDownload.describe("Models", () => {
  testDownload(
    "shows download progress, explains a failed download, and lets you retry",
    async ({ page, modelRequests }) => {
      await openPage(page, "Models");
      const model = page.getByRole("article").filter({
        has: page.getByRole("heading", { name: "Parakeet Unified 0.6B (English)", exact: true }),
      });
      const download = model.getByRole("button", { name: "Download", exact: true });
      const progress = { id: parakeetId, done: 1_000_000, total: 2_000_000 };

      await test.step("Start a download and show progress", async () => {
        await download.click();
        await expect
          .poll(() => modelRequests)
          .toEqual([{ command: "download_model", id: parakeetId }]);
        await expect(model.getByRole("button", { name: "Cancel" })).toBeVisible();
        await emitDesktopEvent(page, "model-progress", { ...progress, finished: false, error: "" });
        await expect(model.getByText("1 MB of 2 MB")).toBeVisible();
      });

      await test.step("Tell the user why the download failed and restore the download button", async () => {
        const error = "The model download was interrupted.";
        await emitDesktopEvent(page, "model-progress", { ...progress, finished: true, error });
        await expect(page.getByText(error, { exact: true })).toBeVisible();
        await expect(model.getByRole("progressbar")).toHaveCount(0);
        await expect(download).toBeEnabled();
      });

      await test.step("Retry the download", async () => {
        await download.click();
        await expect
          .poll(() => modelRequests)
          .toEqual([
            { command: "download_model", id: parakeetId },
            { command: "download_model", id: parakeetId },
          ]);
        await expect(model.getByRole("progressbar")).toHaveAttribute("value", "0");
        await expect(model.getByRole("button", { name: "Cancel" })).toBeVisible();
      });
    },
  );

  testDownload(
    "shows an existing download and cancels it for the intended model",
    async ({ page, modelRequests }) => {
      await openPage(page, "Models");
      const model = page.getByRole("article").filter({
        has: page.getByRole("heading", { name: "Parakeet Unified 0.6B (English)", exact: true }),
      });
      const progress = { id: parakeetId, done: 1_000_000, total: 2_000_000 };
      await expect(model.getByRole("button", { name: "Download", exact: true })).toBeVisible();
      await emitDesktopEvent(page, "model-progress", { ...progress, finished: false, error: "" });
      await expect(model.getByText("1 MB of 2 MB")).toBeVisible();
      await model.getByRole("button", { name: "Cancel" }).click();
      await expect
        .poll(() => modelRequests)
        .toEqual([{ command: "cancel_download", id: parakeetId }]);
      await emitDesktopEvent(page, "model-progress", { ...progress, finished: true, error: "" });
      await expect(model.getByRole("progressbar")).toHaveCount(0);
      await expect(model.getByRole("button", { name: "Download", exact: true })).toBeEnabled();
    },
  );
});

const testModelSetup = test.extend<{
  modelServer: { reachable: boolean; pulled: boolean; pullRequests: unknown[] };
  speechModel: { inUse: boolean };
}>({
  modelServer: async ({}, use) => use({ reachable: true, pulled: false, pullRequests: [] }),
  speechModel: async ({}, use) => use({ inUse: true }),
  mockCommand: async ({ modelServer, speechModel }, use) => {
    let installed = true;
    await use({
      reply(command, args) {
        switch (command) {
          case "get_status":
            return {
              value: desktopStatus({
                speech_ready: false,
                speech_error: "Could not load the speech model.",
              }),
            };
          case "models":
            return {
              value: [
                {
                  id: "speech-for-test",
                  name: "Test speech model",
                  bytes: 2_000_000,
                  notes: "Runs locally.",
                  wants_gpu: false,
                  streaming: false,
                  installed,
                  active: true,
                  teacher: true,
                },
              ],
            };
          case "delete_model":
            expect(args.id).toBe("speech-for-test");
            if (speechModel.inUse) {
              return { error: "The speech model is still in use." };
            }
            installed = false;
            return { value: null };
          case "download_model":
            expect(args.id).toBe("speech-for-test");
            return { error: "No space for the model." };
          case "rewrite_status":
            return {
              value: {
                reachable: modelServer.reachable,
                models: !modelServer.reachable
                  ? []
                  : modelServer.pulled
                    ? ["example-cleanup:latest"]
                    : ["another-model"],
              },
            };
          case "pull_rewrite_model":
            modelServer.pullRequests.push(args.model);
            return { value: null };
        }
      },
    });
  },
});

testModelSetup.describe("Model setup", () => {
  testModelSetup(
    "removes a broken speech model and reports why its replacement could not start downloading",
    async ({ page, speechModel }) => {
      await expect(page.getByRole("status")).toContainText("Could not load the speech model.");
      await openPage(page, "Models");
      const card = page.getByRole("article").filter({ hasText: "Test speech model" });
      await expect(card.getByText("Nightly review", { exact: true })).toBeVisible();
      await card.getByRole("button", { name: "Delete", exact: true }).click();
      await card.getByRole("button", { name: "Delete it?" }).click();
      await expect(page.getByText("The speech model is still in use.")).toBeVisible();
      await expect(card.getByRole("button", { name: "Delete", exact: true })).toBeEnabled();
      speechModel.inUse = false;
      await card.getByRole("button", { name: "Delete", exact: true }).click();
      await card.getByRole("button", { name: "Delete it?" }).click();
      const download = card.getByRole("button", { name: "Download", exact: true });
      await download.click();
      await expect(page.getByText("No space for the model.")).toBeVisible();
      await expect(download).toBeEnabled();
    },
  );

  testModelSetup(
    "reports when the chosen language model is available and when the server goes offline",
    async ({ page, modelServer }) => {
      await page.clock.install();
      await openPage(page, "Models");
      const download = page.getByRole("button", { name: "Download with Ollama" });
      await expect(download).toBeDisabled();
      const refresh = page.getByRole("button", { name: "Refresh" });
      await refresh.focus();
      await page.keyboard.press("Enter");
      await expect(page.getByText("Connected", { exact: true })).toBeVisible();
      await expect(refresh).toBeFocused();
      const model = page.getByLabel("Model", { exact: true });
      await model.clear();
      await expect(download).toBeEnabled();
      await model.fill("example-cleanup");
      await download.click();
      await expect.poll(() => modelServer.pullRequests).toEqual(["example-cleanup"]);
      await expect(page.getByText("Starting", { exact: true })).toBeVisible();
      await emitDesktopEvent(page, "rewrite-progress", {
        id: "example-cleanup",
        done: 1_000_000,
        total: 2_000_000,
        finished: false,
        error: "",
      });
      await expect(page.getByText("1 MB of 2 MB", { exact: true })).toBeVisible();
      await emitDesktopEvent(page, "rewrite-progress", {
        id: "example-cleanup",
        done: 1_000_000,
        total: 2_000_000,
        finished: true,
        error: "Ollama lost the connection during download.",
      });
      await expect(page.getByRole("alert")).toHaveText(
        "Ollama lost the connection during download.",
      );
      await expect(page.getByRole("progressbar")).toHaveCount(0);
      await expect(download).toBeEnabled();
      await download.click();
      await expect
        .poll(() => modelServer.pullRequests)
        .toEqual(["example-cleanup", "example-cleanup"]);
      await expect(page.getByRole("progressbar")).toBeVisible();
      modelServer.pulled = true;
      await emitDesktopEvent(page, "rewrite-progress", {
        id: "example-cleanup",
        done: 2_000_000,
        total: 2_000_000,
        finished: true,
        error: "",
      });
      await expect(page.getByText("example-cleanup is ready", { exact: true })).toBeVisible();
      await expect(page.getByText("example-cleanup is downloaded", { exact: true })).toBeVisible();
      await expect(download).toBeHidden();
      modelServer.reachable = false;
      await page.clock.fastForward(10_500);
      await expect(page.getByText(/Can't reach the server/)).toBeVisible();
      await expect(download).toBeDisabled();
    },
  );

  testModelSetup("saves local performance and remote speech preferences", async ({ page }) => {
    await openPage(page, "Models");
    const device = page.getByLabel("Run speech on");
    const timeout = page.getByLabel("Give up after");
    const remote = page.getByLabel("Address", { exact: true });
    const server = page.getByLabel("Server", { exact: true });
    const rewrite = page.getByRole("switch", { name: "Tidy text with a language model" });
    const minWords = page.getByLabel("Skip short dictations");
    await rewrite.check();
    await server.fill("http://localhost:11435/v1");
    await server.press("Tab");
    await waitForSavedSettings(page, {
      rewrite: { enabled: true, url: "http://localhost:11435/v1" },
    });
    await page.getByRole("button", { name: "Use Ollama default" }).click();
    await expect(server).toHaveValue("http://127.0.0.1:11434");
    await minWords.fill("12");
    await minWords.press("Tab");
    await device.selectOption("cpu");
    await timeout.clear();
    await timeout.press("Tab");
    await expect(timeout).toHaveValue("500");
    await timeout.fill("1500");
    await timeout.press("Tab");
    await page.getByText("Remote speech server", { exact: true }).click();
    await remote.fill("http://localhost:8080/v1");
    await remote.press("Tab");
    await page.getByLabel("Key", { exact: true }).fill("test-key");
    await page.getByLabel("Key", { exact: true }).press("Tab");
    await page.getByLabel("Model name", { exact: true }).fill("local-transcriber");
    await page.getByLabel("Model name", { exact: true }).press("Tab");
    await waitForSavedSettings(page, {
      speech: {
        device: "cpu",
        remote_url: "http://localhost:8080/v1",
        remote_key: "test-key",
        remote_model: "local-transcriber",
      },
      rewrite: { timeout_ms: 1500, min_words: 12, enabled: true, url: "http://127.0.0.1:11434" },
    });

    await page.reload();
    await openPage(page, "Models");
    await expect(device).toHaveValue("cpu");
    await expect(timeout).toHaveValue("1500");
    await expect(minWords).toHaveValue("12");
    await expect(rewrite).toBeChecked();
    await expect(server).toHaveValue("http://127.0.0.1:11434");
    await page.getByText("Remote speech server", { exact: true }).click();
    await expect(remote).toHaveValue("http://localhost:8080/v1");
    await expect(page.getByLabel("Key", { exact: true })).toHaveValue("test-key");
    await expect(page.getByLabel("Model name", { exact: true })).toHaveValue("local-transcriber");
  });

  testModelSetup(
    "lets the language model think first, for as long as the user allows",
    async ({ page }) => {
      await openPage(page, "Models");
      const thinking = page.getByRole("switch", { name: "Let the model think first" });
      const budget = page.getByLabel("Thinking budget");

      await test.step("Start with thinking off and a short budget", async () => {
        await expect(thinking).not.toBeChecked();
        await expect(budget).toHaveValue("64");
      });

      await test.step("Turn thinking on and give it more time", async () => {
        await thinking.check();
        await budget.fill("128");
        await budget.press("Tab");
        await waitForSavedSettings(page, { rewrite: { thinking: true, thinking_budget: 128 } });
      });

      await test.step("Keep both choices after the app reloads", async () => {
        await page.reload();
        await openPage(page, "Models");
        await expect(thinking).toBeChecked();
        await expect(budget).toHaveValue("128");
      });

      await test.step("Turn thinking off and keep the budget for next time", async () => {
        await thinking.uncheck();
        await waitForSavedSettings(page, { rewrite: { thinking: false, thinking_budget: 128 } });
      });
    },
  );
});

const delayedServer = test.extend<{
  checks: { pending: ReturnType<typeof deferred<void>>; count: number };
}>({
  checks: async ({}, use) => use({ pending: deferred<void>(), count: 0 }),
  mockCommand: async ({ checks }, use) => {
    await use({
      async reply(command) {
        if (command !== "rewrite_status") return;
        if (++checks.count === 1) {
          await checks.pending.promise;
          return { value: { reachable: true, models: ["old-server-model"] } };
        }
        return { value: { reachable: false, models: [] } };
      },
    });
  },
});

delayedServer(
  "Models ignores a slow reply from the old server after the address changes",
  async ({ page, checks }) => {
    await page.clock.install();
    await openPage(page, "Models");
    const refresh = page.getByRole("button", { name: "Refresh" });
    await refresh.click();
    await expect.poll(() => checks.count).toBe(1);
    const address = page.getByLabel("Server", { exact: true });
    await address.fill("http://localhost:11435/v1");
    await address.press("Tab");
    await expect.poll(() => checks.count).toBe(2);
    await expect(page.getByText(/Can't reach the server/)).toBeVisible();
    checks.pending.resolve();
    await expect(refresh).toBeEnabled();
    await expect(page.getByText(/Can't reach the server/)).toBeVisible();
    await expect(page.getByRole("button", { name: "Download with Ollama" })).toBeDisabled();
    await openPage(page, "Home");
    await page.clock.fastForward(10_500);
    expect(checks.count).toBe(2);
  },
);
