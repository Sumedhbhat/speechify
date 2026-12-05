import { copyFile, mkdir, rm, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { deferred, expect, test } from "../support/test.ts";
import { addTestDictations, deliverDesktopReply, emitDesktopEvent, entry } from "../support/ui.ts";

test.describe("History", () => {
  test("shows the seeded dictations with their apps and flags", async ({ page }) => {
    await expect(page.locator(".history .entry")).toHaveCount(4);
    await expect(
      page.getByText("Words this week", { exact: true }).locator("xpath=following-sibling::dd[1]"),
    ).toHaveText("41");
    await expect(entry(page, "get hub").locator(".entry-app")).toHaveText("Slack");
    await expect(entry(page, "user count").locator(".chip.warn")).toHaveText("Flagged");
  });

  test("finds dictations by what was said", async ({ page }) => {
    const search = page.getByLabel("Search history");
    const entries = page.locator(".history .entry");
    await expect(entries).toHaveCount(4);

    await test.step("Search for Priya", async () => {
      await search.fill("Priya");
      await expect(entries).toHaveCount(1);
      await expect(entries).toContainText(["Hi Priya"]);
    });

    await test.step("Try an unmatched search, then clear it", async () => {
      await search.fill("zebra crossing");
      await expect(page.getByText("Nothing matches")).toBeVisible();
      await search.clear();
      await expect(entries).toHaveCount(4);
    });
  });

  test("loads older dictations and explains when a clean-up answer was discarded", async ({
    page,
  }) => {
    const older = "An archived dictation";
    await addTestDictations(page, [
      { text: older, minutes_ago: 370 * 24 * 60, rewrite_ms: 200 },
      ...Array.from({ length: 50 }, (_, index) => ({ text: `Recent dictation ${index + 1}` })),
    ]);
    const more = page.getByRole("button", { name: "Load more" });
    await expect(more).toBeVisible();
    await expect(entry(page, older)).toHaveCount(0);
    await more.click();
    await expect(more).toBeHidden();
    const row = entry(page, older);
    await expect(row).toContainText("Language model answer not used");
    await row.getByRole("button", { name: "Show details" }).click();
    await expect(
      row.getByText("The language model was asked, but its answer was not used"),
    ).toBeVisible();
    const date = page.getByRole("heading", { level: 3, name: /\d{4}/ }).last();
    await expect(date).toBeVisible();
  });

  test("closes an edit when a search excludes it and opens it without the abandoned draft", async ({
    page,
  }) => {
    const row = entry(page, "get hub");
    await row.getByRole("button", { name: "Edit" }).click();
    const editor = page.getByRole("textbox", { name: "Corrected text" });
    await editor.fill("A draft outside this search");
    const search = page.getByRole("searchbox", { name: "Search history" });
    await search.fill("variable");
    await expect(entry(page, "Rename the variable")).toBeVisible();
    await expect(editor).toHaveCount(0);
    await search.clear();
    await expect(row.getByRole("button", { name: "Edit" })).toBeVisible();
    await expect(row).toContainText("I pushed the fix to get hub.");
  });

  test("shows what the recogniser heard next to what was typed", async ({ page }) => {
    const row = entry(page, "get hub");
    await row.getByRole("button", { name: "Show details" }).click();
    await expect(
      row.getByText("Heard", { exact: true }).locator("xpath=following-sibling::dd[1]"),
    ).toHaveText("i pushed the fix to get hub can you review it");
    await expect(
      row.getByText("Typed", { exact: true }).locator("xpath=following-sibling::dd[1]"),
    ).toHaveText("I pushed the fix to get hub. Can you review it?");
  });

  test("shows where the time went after releasing the dictation shortcut", async ({ page }) => {
    const row = entry(page, "get hub");
    await row.getByRole("button", { name: "Show details" }).click();
    await expect(
      row.getByText("0.10 s + 0.21 s + 0.07 s = 0.38 s", { exact: false }),
    ).toBeVisible();
    await expect(
      row.getByText("stop mic 20 ms → speech 100 ms → clean-up 210 ms → paste 50 ms"),
    ).toBeVisible();
    await expect(
      row.getByText("load 25 ms, prompt 45 ms / 80 tokens, answer 130 ms / 11 tokens"),
    ).toBeVisible();
    await row.getByRole("button", { name: "Hide details" }).click();
    await expect(row.getByText("Wait", { exact: true })).toHaveCount(0);
  });

  test("explains partial timing data for commands and failed clean-up calls", async ({ page }) => {
    const command = "Hello from the command model.";
    const fallback = "The rules supplied this result.";
    await addTestDictations(page, [
      {
        text: command,
        minutes_ago: 3 * 24 * 60,
        command: true,
        rewritten: true,
        rewrite_model: "local-writer",
        trace: [
          { stage: "speech", at_ms: 0, ms: 0 },
          { stage: "cleanup", at_ms: 1, ms: 0 },
          { stage: "model", at_ms: 1, ms: 100, model: { prompt_ms: 40, answer_tokens: 5 } },
        ],
      },
      {
        text: fallback,
        rewrite_ms: 150,
        trace: [
          { stage: "model", at_ms: 0, ms: 100 },
          { stage: "model", at_ms: 100, ms: 50, model: {} },
        ],
      },
    ]);
    const commandRow = entry(page, command);
    await expect(commandRow.getByText("Command", { exact: true })).toBeVisible();
    await commandRow.getByRole("button", { name: "Show details" }).click();
    await expect(
      commandRow.getByText("Written by the language model (local-writer)"),
    ).toBeVisible();
    await expect(
      commandRow.getByText("speech 0 ms → clean-up 0 ms", { exact: true }),
    ).toBeVisible();
    await expect(
      commandRow.getByText("prompt 40 ms, answer 5 tokens", { exact: true }),
    ).toBeVisible();
    const fallbackRow = entry(page, fallback);
    await fallbackRow.getByRole("button", { name: "Show details" }).click();
    await expect(
      fallbackRow.getByText("The language model was asked, but its answer was not used"),
    ).toBeVisible();
    await expect(fallbackRow.getByText("Language model", { exact: true })).toHaveCount(0);
  });

  test("keeps an open draft when new history arrives and discards it on cancel", async ({
    page,
  }) => {
    const row = entry(page, "get hub");
    await row.getByRole("button", { name: "Edit" }).click();
    const editor = page.getByRole("textbox", { name: "Corrected text" });
    await editor.fill("Keep this draft until I cancel.");
    const incoming = "A new dictation arrived during editing.";
    await addTestDictations(page, [{ text: incoming }]);
    const saved = await page.evaluate(
      (search) => window.invokeSpeechifyTest("history", { search, limit: 10, offset: 0 }),
      incoming,
    );
    expect(saved).toMatchObject({ value: [{ text: incoming }] });
    await expect(editor).toHaveValue("Keep this draft until I cancel.");
    await expect(editor).toBeFocused();
    await expect(entry(page, incoming)).toHaveCount(0);
    await page.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(entry(page, incoming)).toBeVisible();
    await expect(editor).toHaveCount(0);
    await expect(row).toContainText("I pushed the fix to get hub.");
  });

  test("plays a stored recording and explains when the file is damaged or gone", async ({
    page,
    libraryDir,
  }) => {
    const audio = join(libraryDir, "audio", "missing-recording.wav");
    await mkdir(join(libraryDir, "audio"), { recursive: true });
    await copyFile(
      resolve(import.meta.dirname, "../../../packages/core/tests/fixtures/jfk.wav"),
      audio,
    );

    const playback = { durations: [] as number[], paused: 0 };
    await page.exposeFunction(
      "observePlayback",
      (event: "started" | "paused", duration?: number) => {
        if (event === "started") playback.durations.push(duration!);
        else playback.paused += 1;
      },
    );
    await page.evaluate(() => {
      const observe = (
        window as Window & {
          observePlayback?: (event: "started" | "paused", duration?: number) => Promise<void>;
        }
      ).observePlayback!;
      const playing = new WeakSet<HTMLMediaElement>();
      // Chromium decodes the real recording without opening the CI runner's audio output.
      HTMLMediaElement.prototype.play = async function () {
        const response = await fetch(this.currentSrc || this.src);
        const context = new OfflineAudioContext(1, 1, 16_000);
        const recording = await context.decodeAudioData(await response.arrayBuffer());
        playing.add(this);
        await observe("started", recording.duration);
      };
      HTMLMediaElement.prototype.pause = function () {
        if (playing.delete(this)) void observe("paused");
      };
    });

    const play = entry(page, "get hub").getByRole("button", { name: "Play recording" });
    await play.click();
    await expect.poll(() => playback.durations).toEqual([11]);
    await play.click();
    await expect.poll(() => playback).toEqual({ durations: [11, 11], paused: 1 });

    await writeFile(audio, "an unreadable recording");
    await play.click();
    await expect(page.getByRole("alert")).toContainText(/decode audio data/i);
    await rm(audio);
    await play.click();
    await expect(page.getByText("This recording is no longer available.")).toBeVisible();
  });

  test("keeps flags and deletions after reopening the page", async ({ page }) => {
    await test.step("Flag Priya's dictation and delete the late arrival", async () => {
      await entry(page, "Hi Priya").getByRole("button", { name: "Flag" }).click();
      await expect(entry(page, "Hi Priya").getByText("Flagged")).toBeVisible();
      await entry(page, "Running 10 minutes late").getByRole("button", { name: "Delete" }).click();
      await expect(page.locator(".history .entry")).toHaveCount(3);
    });

    await test.step("Reload and check the saved history", async () => {
      await page.reload();
      await expect(page.locator(".history .entry")).toHaveCount(3);
      await expect(entry(page, "Running 10 minutes late")).toHaveCount(0);
      await expect(entry(page, "Hi Priya").getByText("Flagged")).toBeVisible();
    });
  });
});

const testDelayedEdit = test.extend<{
  delayedEdit: { finish: () => void; pending: Promise<void> };
}>({
  delayedEdit: async ({}, use) => {
    let resume!: () => void;
    const pending = new Promise<void>((resolve) => (resume = resolve));
    await use({ pending, finish: resume });
  },
  mockCommand: async ({ delayedEdit }, use) => {
    await use({
      async reply(command) {
        if (command === "edit_dictation") await delayedEdit.pending;
        return undefined;
      },
    });
  },
});

testDelayedEdit(
  "History shows a completed correction without closing another open draft",
  async ({ page, delayedEdit }) => {
    const first = entry(page, "get hub");
    const second = entry(page, "Rename the variable");
    const editor = page.getByRole("textbox", { name: "Corrected text" });
    await first.getByRole("button", { name: "Edit" }).click();
    await editor.fill("The first dictation has been corrected.");
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await second.getByRole("button", { name: "Edit" }).click();
    await editor.fill("A different, still open draft.");
    delayedEdit.finish();
    await expect(entry(page, "The first dictation has been corrected.")).toBeVisible();
    await expect(editor).toHaveValue("A different, still open draft.");
  },
);

const lateCorrection = test.extend<{
  correction: { pending: ReturnType<typeof deferred<{ value: [] }>>; submitted: boolean };
}>({
  correction: async ({}, use) => use({ pending: deferred(), submitted: false }),
  mockCommand: async ({ correction }, use) => {
    await use({
      reply(command) {
        if (command !== "edit_dictation") return;
        correction.submitted = true;
        return correction.pending.promise;
      },
    });
  },
});

lateCorrection(
  "History can delete a dictation with a save in flight and show new arrivals",
  async ({ page, correction }) => {
    const row = entry(page, "get hub");
    await row.getByRole("button", { name: "Edit" }).click();
    const editor = page.getByRole("textbox", { name: "Corrected text" });
    await editor.fill("A correction being saved.");
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await expect.poll(() => correction.submitted).toBe(true);

    const arrival = "A dictation arrived while editing.";
    await addTestDictations(page, [{ text: arrival }]);
    await expect(entry(page, arrival)).toHaveCount(0);
    await page
      .getByRole("listitem")
      .filter({ has: editor })
      .getByRole("button", { name: "Delete", exact: true })
      .click();
    await expect(entry(page, arrival)).toBeVisible();
    await expect(editor).toHaveCount(0);
    await deliverDesktopReply(page, "edit_dictation", () =>
      correction.pending.resolve({ value: [] }),
    );
    await expect(page.getByRole("alert")).toHaveCount(0);

    await page.reload();
    await expect(entry(page, arrival)).toBeVisible();
    await expect(row).toHaveCount(0);
  },
);

const testHistoryRefresh = test.extend<{ storage: { unavailable: boolean } }>({
  storage: async ({}, use) => use({ unavailable: false }),
  mockCommand: async ({ storage }, use) => {
    await use({
      reply(command) {
        if (command === "history" && storage.unavailable) {
          return { error: "Could not refresh history." };
        }
      },
    });
  },
});

testHistoryRefresh(
  "History can close a draft and recover when a pending refresh fails",
  async ({ page, storage }) => {
    const first = entry(page, "get hub");
    await first.getByRole("button", { name: "Edit" }).click();
    const draft = page.getByRole("textbox", { name: "Corrected text" });
    await draft.fill("Discard this unsaved draft");
    storage.unavailable = true;
    const alerts = page.getByText("Could not refresh history.", { exact: true });
    await emitDesktopEvent(page, "history-changed", null);
    await page.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(alerts).toHaveCount(1);
    await expect(draft).toHaveCount(0);
    await expect(first).toBeVisible();

    await emitDesktopEvent(page, "history-changed", null);
    await expect(alerts).toHaveCount(2);
    storage.unavailable = false;
    const newText = "A new dictation after storage recovered.";
    await addTestDictations(page, [{ text: newText }]);
    await expect(entry(page, newText)).toBeVisible();
  },
);

const delayedFlag = test.extend<{
  flagWrite: { pending: ReturnType<typeof deferred<void>>; requests: number };
}>({
  flagWrite: async ({}, use) => use({ pending: deferred<void>(), requests: 0 }),
  mockCommand: async ({ flagWrite }, use) => {
    await use({
      async reply(command) {
        if (command === "flag_dictation") {
          flagWrite.requests += 1;
          await flagWrite.pending.promise;
        }
      },
    });
  },
});

delayedFlag(
  "History saves a single flag when the user clicks twice and searches away",
  async ({ page, flagWrite }) => {
    const row = entry(page, "get hub");
    const flag = row.getByRole("button", { name: "Flag for review" });
    await flag.dblclick();
    await expect.poll(() => flagWrite.requests).toBe(1);
    const search = page.getByRole("searchbox", { name: "Search history" });
    await search.fill("Priya");
    await expect(row).toHaveCount(0);
    flagWrite.pending.resolve();
    await expect
      .poll(async () => {
        const result = await page.evaluate(() =>
          window.invokeSpeechifyTest("history", { search: "get hub", limit: 1, offset: 0 }),
        );
        return "value" in result && result.value[0]?.flagged;
      })
      .toBe(true);
    expect(flagWrite.requests).toBe(1);
    await search.clear();
    await expect(row.getByRole("button", { name: "Unflag" })).toBeVisible();
  },
);

test.describe("History write failures", () => {
  test.use({
    mockCommand: {
      reply(command, args) {
        if (command === "edit_dictation") return { error: "Could not save the correction." };
        if (command === "flag_dictation") return { error: "Could not flag the dictation." };
        if (command === "delete_dictations") {
          return {
            error: args.ids ? "Could not delete the dictation." : "Could not clear history.",
          };
        }
      },
    },
  });

  test("retains a draft and leaves stored dictations unchanged when writes fail", async ({
    page,
  }) => {
    const row = entry(page, "get hub");
    const flag = row.getByRole("button", { name: "Flag for review" });
    await flag.click();
    await expect(page.getByText("Could not flag the dictation.")).toBeVisible();
    await expect(flag).toHaveAttribute("aria-pressed", "false");
    await row.getByRole("button", { name: "Delete", exact: true }).click();
    await expect(page.getByText("Could not delete the dictation.")).toBeVisible();
    await expect(row).toBeVisible();
    await page.getByRole("button", { name: "Clear history" }).click();
    await page.getByRole("button", { name: "Click again to delete everything" }).click();
    await expect(page.getByText("Could not clear history.")).toBeVisible();
    await expect(page.getByRole("region", { name: "History" }).getByRole("listitem")).toHaveCount(
      4,
    );
    await row.getByRole("button", { name: "Edit" }).click();
    const editor = page.getByRole("textbox", { name: "Corrected text" });
    await editor.fill("Keep this unsaved correction");
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await expect(page.getByText("Could not save the correction.")).toBeVisible();
    await expect(editor).toHaveValue("Keep this unsaved correction");
  });
});

const testHistoryCopy = test.extend({
  mockCommand: async ({}, use) => {
    let attempt = 0;
    await use({
      reply(command, args) {
        if (command !== "copy_text") return;
        expect(args.text).toBe(
          "Hi Priya,\n\nThanks for the notes from yesterday. I will send the deck by Friday.",
        );
        return ++attempt === 1 ? { error: "Clipboard unavailable." } : { value: null };
      },
    });
  },
});

testHistoryCopy.describe("History clipboard", () => {
  testHistoryCopy(
    "keeps a dictation intact after a copy error and confirms a successful retry",
    async ({ page }) => {
      const row = entry(page, "Hi Priya");
      const copy = row.getByRole("button", { name: "Copy", exact: true });
      await copy.click();
      await expect(page.getByRole("alert")).toHaveText("Clipboard unavailable.");
      await expect(row.getByText(/Thanks for the notes from yesterday/)).toBeVisible();
      await copy.click();
      await expect(page.getByText("Copied", { exact: true })).toBeVisible();
    },
  );
});
