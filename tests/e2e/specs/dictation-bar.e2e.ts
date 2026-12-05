import { deferred, expect, test } from "../support/test.ts";
import { deliverDesktopReply, emitDesktopEvent } from "../support/ui.ts";

const testBar = test.extend<{
  barRequests: {
    actions: unknown[];
    hitRegions: unknown[];
    rejectNextHit?: ReturnType<typeof deferred<{ error: string }>>;
    rejectedIndex?: number;
  };
}>({
  entryPoint: "/bar.html",
  barRequests: async ({}, use) => use({ actions: [], hitRegions: [] }),
  mockCommand: async ({ barRequests }, use) => {
    await use({
      reply(command, args) {
        if (command === "bar_action") {
          barRequests.actions.push(args.action);
          return { value: null };
        }
        if (command === "bar_hit") {
          barRequests.hitRegions.push(args.rects);
          if (barRequests.rejectNextHit) {
            const reply = barRequests.rejectNextHit.promise;
            barRequests.rejectedIndex = barRequests.hitRegions.length - 1;
            delete barRequests.rejectNextHit;
            return reply;
          }
          return { value: null };
        }
      },
    });
  },
});

testBar.describe("Dictation bar", () => {
  testBar(
    "sends finish and cancel actions and renders processing, busy, and completion states",
    async ({ page, barRequests }) => {
      const start = page.getByRole("button", { name: "Click to dictate" });
      await expect(start).toBeVisible();

      await test.step("Finish and cancel reach the desktop while dictation is active", async () => {
        await emitDesktopEvent(page, "bar", { state: "listening", command: false, locked: true });
        await expect(start).toHaveCount(0);
        await page.getByRole("button", { name: "Finish dictation" }).click();
        await expect.poll(() => barRequests.actions).toEqual(["click"]);
        await page.getByRole("button", { name: "Cancel dictation" }).click();
        await expect.poll(() => barRequests.actions).toEqual(["click", "cancel"]);
      });

      await test.step("Render the desktop's processing state and busy notice", async () => {
        await emitDesktopEvent(page, "bar", { state: "processing" });
        await expect(page.getByText("Working on it", { exact: true })).toBeAttached();
        await expect(start).toHaveCount(0);
        await emitDesktopEvent(page, "bar", {
          state: "notice",
          message: "Still working on your last dictation",
          error: false,
          undo: false,
        });
        await expect(page.getByRole("status")).toHaveText("Still working on your last dictation");
      });

      await test.step("Report completion and return to the idle bar", async () => {
        await emitDesktopEvent(page, "bar", { state: "done", words: 3 });
        await expect(page.getByText("3 words", { exact: true }).first()).toBeVisible();
        await expect(page.getByRole("status")).toHaveCount(0);
        await expect(start).toBeVisible();
      });
    },
  );

  testBar(
    "announces a speech model error and sends another dictation request on retry",
    async ({ page, barRequests }) => {
      const start = page.getByRole("button", { name: "Click to dictate" });
      await start.click();
      await expect.poll(() => barRequests.actions).toEqual(["click"]);
      await emitDesktopEvent(page, "bar", { state: "processing" });
      await emitDesktopEvent(page, "bar", {
        state: "notice",
        message: "The speech model could not be loaded.",
        error: true,
        undo: false,
      });
      await expect(page.getByRole("alert")).toHaveText("The speech model could not be loaded.");
      await expect(start).toBeEnabled();
      await start.click();
      await expect.poll(() => barRequests.actions).toEqual(["click", "click"]);
    },
  );

  testBar(
    "shows the desktop hover hint and sends an undo request for a cancelled dictation",
    async ({ page, barRequests }) => {
      const start = page.getByRole("button", { name: "Click to dictate" });
      await expect(start).toBeVisible();
      await emitDesktopEvent(page, "bar-hover", true);
      await expect(start.getByText("Click to dictate")).toHaveCSS("opacity", "1");
      await emitDesktopEvent(page, "bar-hover", false);
      await expect(start.getByText("Click to dictate")).toHaveCSS("opacity", "0");
      await emitDesktopEvent(page, "bar", {
        state: "notice",
        message: "Dictation cancelled",
        error: false,
        undo: true,
      });
      await page.getByRole("button", { name: "Undo" }).click();
      await expect.poll(() => barRequests.actions).toEqual(["undo"]);
    },
  );

  testBar("shows command listening and reacts to speech with reduced motion", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    const start = new Date("2026-01-10T12:00:00Z");
    await page.clock.install({ time: start });
    await page.clock.pauseAt(new Date(start.getTime() + 60_000));
    await emitDesktopEvent(page, "bar", { state: "listening", command: true, locked: false });
    await expect(page.getByText("Command", { exact: true })).toBeVisible();
    await expect(page.getByText("Listening for a command", { exact: true })).toBeAttached();
    await expect(page.getByRole("button", { name: "Finish dictation" })).toHaveCount(0);

    const bar = page.locator(".wave-bar").first();
    const height = () => bar.evaluate((element) => element.getBoundingClientRect().height);
    await page.clock.runFor(20);
    const idleHeight = await height();
    await emitDesktopEvent(page, "level", 1);
    await page.clock.runFor(32);
    const speakingHeight = await height();
    expect(speakingHeight).toBeGreaterThan(idleHeight);
    await page.clock.runFor(120);
    await emitDesktopEvent(page, "level", 1);
    await page.clock.runFor(32);
    expect(await height()).toBeCloseTo(speakingHeight, 2);

    await emitDesktopEvent(page, "bar", { state: "done", words: 1 });
    await expect(page.getByText("1 word", { exact: true }).first()).toBeVisible();
    await emitDesktopEvent(page, "bar", { state: "done", words: 0 });
    await expect(page.getByText("Done", { exact: true }).first()).toBeVisible();
  });

  testBar(
    "retries registering the same click targets after a desktop error",
    async ({ page, barRequests }) => {
      await expect.poll(() => barRequests.hitRegions.length).toBeGreaterThan(0);
      const failed = deferred<{ error: string }>();
      barRequests.rejectNextHit = failed;
      await page.setViewportSize({ width: 1000, height: 600 });
      await expect.poll(() => barRequests.rejectedIndex).toBeDefined();
      const rejectedIndex = barRequests.rejectedIndex!;
      const bounds = await page.getByRole("button", { name: "Click to dictate" }).boundingBox();
      expect(bounds).not.toBeNull();
      const { x, y, width, height } = bounds!;
      const target = [[x, y, width, height].map(Math.round)];
      expect(barRequests.hitRegions[rejectedIndex]).toEqual(target);
      await deliverDesktopReply(page, "bar_hit", () =>
        failed.resolve({ error: "Could not register the bar's click targets." }),
      );
      await expect.poll(() => barRequests.hitRegions.slice(rejectedIndex + 1)).toEqual([]);
      await emitDesktopEvent(page, "bar", { state: "idle" });
      await expect.poll(() => barRequests.hitRegions.slice(rejectedIndex + 1)).toEqual([target]);
    },
  );
});

const testClipboard = test.extend({
  entryPoint: "/bar.html",
  mockCommand: async ({}, use) => {
    let failed = false;
    await use({
      reply(command, args) {
        if (command === "bar_hit" || command === "bar_action") return { value: null };
        if (command !== "copy_text") return;
        expect(args.text).toBe("Copy this exact transcript.");
        if (!failed) {
          failed = true;
          return { error: "The clipboard was busy." };
        }
        return { value: null };
      },
    });
  },
});

testClipboard.describe("Dictation recovery", () => {
  testClipboard(
    "keeps fallback text when copying fails and closes the card after a retry",
    async ({ page }) => {
      await expect(page.getByRole("button", { name: "Click to dictate" })).toBeVisible();
      await emitDesktopEvent(page, "bar", {
        state: "card",
        text: "Copy this exact transcript.",
        message: "Speechify could not paste into the focused app.",
      });
      const card = page.getByRole("dialog", { name: "Dictated text" });
      const copy = card.getByRole("button", { name: "Copy", exact: true });
      await expect(card.getByText("Speechify could not paste into the focused app.")).toBeVisible();
      await copy.click();
      await expect(card.getByText("The clipboard was busy.")).toBeVisible();
      await expect(card.getByText("Copy this exact transcript.")).toBeVisible();
      await copy.click();
      await expect(card.getByRole("button", { name: "Copied" })).toBeVisible();
      await expect(card).toHaveCount(0);
    },
  );
});

const delayedCopy = test.extend<{
  clipboard: {
    pending: ReturnType<typeof deferred<void>>;
    text: string | undefined;
    actions: unknown[];
  };
}>({
  entryPoint: "/bar.html",
  clipboard: async ({}, use) => use({ pending: deferred<void>(), text: undefined, actions: [] }),
  mockCommand: async ({ clipboard }, use) => {
    await use({
      async reply(command, args) {
        if (command === "bar_hit") return { value: null };
        if (command === "bar_action") {
          clipboard.actions.push(args.action);
          return { value: null };
        }
        if (command !== "copy_text") return;
        clipboard.text = String(args.text);
        await clipboard.pending.promise;
        return { value: null };
      },
    });
  },
});

delayedCopy(
  "Dictation recovery keeps a newer transcript when copying an older one finishes late",
  async ({ page, clipboard }) => {
    await expect(page.getByRole("button", { name: "Click to dictate" })).toBeVisible();
    await page.clock.install();
    await emitDesktopEvent(page, "bar", { state: "card", text: "First transcript", message: "" });
    const card = page.getByRole("dialog", { name: "Dictated text" });
    await card.getByRole("button", { name: "Copy" }).click();
    await expect.poll(() => clipboard.text).toBe("First transcript");
    await emitDesktopEvent(page, "bar", { state: "card", text: "Newer transcript", message: "" });
    await deliverDesktopReply(page, "copy_text", clipboard.pending.resolve, "First transcript");
    await page.clock.runFor(1_100);
    await expect(card.getByText("Newer transcript", { exact: true })).toBeVisible();
    await expect(card.getByRole("button", { name: "Copy", exact: true })).toBeEnabled();
    expect(clipboard.actions).toEqual([]);
  },
);
