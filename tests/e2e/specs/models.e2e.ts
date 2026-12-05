import { desktopStatus, expect, test } from "../support/test.ts";
import { emitDesktopEvent, openPage, waitForSavedSettings } from "../support/ui.ts";

test.describe("Models", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "download_model") return { value: null };
        if (command === "rewrite_status") return { value: { reachable: false, models: [] } };
      },
    },
  });

  test("shows download progress, explains a failed download, and lets you retry", async ({
    page,
  }) => {
    await openPage(page, "Models");
    const model = page.getByRole("article").filter({
      has: page.getByRole("heading", { name: "Parakeet Unified 0.6B (English)", exact: true }),
    });
    const download = model.getByRole("button", { name: "Download", exact: true });
    const progress = { id: "parakeet-unified-en-0.6b", done: 1_000_000, total: 2_000_000 };

    await test.step("Start a download and show progress", async () => {
      await download.click();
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
      await expect(model.getByRole("progressbar")).toHaveAttribute("value", "0");
      await expect(model.getByRole("button", { name: "Cancel" })).toBeVisible();
    });
  });
});

const testModelSetup = test.extend({
  mockCommand: async ({}, use) => {
    let installed = true;
    let pulled = false;
    await use({
      reply(command) {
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
            installed = false;
            return { value: null };
          case "download_model":
            return { error: "No space for the model." };
          case "rewrite_status":
            return {
              value: {
                reachable: true,
                models: pulled ? ["example-cleanup:latest"] : ["another-model"],
              },
            };
          case "pull_rewrite_model":
            pulled = true;
            return { value: null };
        }
      },
    });
  },
});

testModelSetup.describe("Model setup", () => {
  testModelSetup(
    "removes a broken speech model and reports why its replacement could not start downloading",
    async ({ page }) => {
      await expect(page.getByRole("status")).toContainText("Could not load the speech model.");
      await openPage(page, "Models");
      const card = page.getByRole("article").filter({ hasText: "Test speech model" });
      await expect(card.getByText("Nightly review", { exact: true })).toBeVisible();
      await card.getByRole("button", { name: "Delete", exact: true }).click();
      await card.getByRole("button", { name: "Delete it?" }).click();
      const download = card.getByRole("button", { name: "Download", exact: true });
      await download.click();
      await expect(page.getByRole("alert")).toHaveText("No space for the model.");
      await expect(download).toBeEnabled();
    },
  );

  testModelSetup(
    "connects to the language server and reports when the chosen model is available",
    async ({ page }) => {
      await page.clock.install();
      await openPage(page, "Models");
      const download = page.getByRole("button", { name: "Download with Ollama" });
      await expect(download).toBeDisabled();
      await page.getByRole("button", { name: "Refresh" }).click();
      await expect(page.getByText("Connected", { exact: true })).toBeVisible();
      const model = page.getByLabel("Model", { exact: true });
      await model.fill("example-cleanup");
      await download.click();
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
        done: 2_000_000,
        total: 2_000_000,
        finished: true,
        error: "",
      });
      await expect(page.getByText("example-cleanup is ready", { exact: true })).toBeVisible();
      await expect(page.getByText("example-cleanup is downloaded", { exact: true })).toBeVisible();
      await expect(download).toBeHidden();
      await page.clock.fastForward(10_500);
      await expect(page.getByText("Connected", { exact: true })).toBeVisible();
    },
  );

  testModelSetup("saves local performance and remote speech preferences", async ({ page }) => {
    await openPage(page, "Models");
    const device = page.getByLabel("Run speech on");
    const timeout = page.getByLabel("Give up after");
    const remote = page.getByLabel("Address", { exact: true });
    await device.selectOption("cpu");
    await timeout.fill("1500");
    await timeout.press("Tab");
    await page.getByText("Remote speech server", { exact: true }).click();
    await remote.fill("http://localhost:8080/v1");
    await remote.press("Tab");
    await page.getByLabel("Model name", { exact: true }).fill("local-transcriber");
    await page.getByLabel("Model name", { exact: true }).press("Tab");
    await waitForSavedSettings(page, {
      speech: {
        device: "cpu",
        remote_url: "http://localhost:8080/v1",
        remote_model: "local-transcriber",
      },
      rewrite: { timeout_ms: 1500 },
    });

    await page.reload();
    await openPage(page, "Models");
    await expect(device).toHaveValue("cpu");
    await expect(timeout).toHaveValue("1500");
    await page.getByText("Remote speech server", { exact: true }).click();
    await expect(remote).toHaveValue("http://localhost:8080/v1");
    await expect(page.getByLabel("Model name", { exact: true })).toHaveValue("local-transcriber");
  });
});
