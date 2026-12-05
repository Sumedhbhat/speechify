import { expect, test } from "../support/test.ts";
import { emitDesktopEvent, openPage } from "../support/ui.ts";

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
