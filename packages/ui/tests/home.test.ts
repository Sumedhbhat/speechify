import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Dictation } from "../src/shared/api";
import { createHomePage } from "../src/pages/home";
import {
  byLabel,
  byText,
  dictation,
  insights,
  makeDeps,
  settle,
  status,
  toasts,
  type,
} from "./fakes";

let ctx: ReturnType<typeof makeDeps>;
const DAY = 86_400;
const now = Math.floor(Date.now() / 1000);

function items(): Dictation[] {
  return [
    dictation({ id: 1, audio: "yes", command: true, text: "First." }),
    dictation({
      id: 2,
      app: "",
      created_at: now - 60,
      teacher_text: "Second, by the teacher.",
      rewritten: false,
      text: "Second.",
    }),
    dictation({ id: 3, created_at: now - DAY, text: "Third.", flagged: true }),
    dictation({
      id: 4,
      created_at: now - 10 * DAY,
      text: "Fourth.",
      rewritten: false,
      rewrite_ms: 0,
    }),
  ];
}

async function setup(list: Dictation[] = items()) {
  ctx.api.history.mockResolvedValue(list);
  const page = createHomePage(ctx.deps);
  document.body.append(page.element);
  await page.show();
  await settle();
  return page;
}

const entries = () => [...document.querySelectorAll<HTMLElement>(".entry")];
const action = (entry: HTMLElement, name: string) =>
  entry.querySelector<HTMLButtonElement>(`[data-action="${name}"]`)!;

beforeEach(() => {
  ctx = makeDeps();
});

describe("home header", () => {
  it("greets and shows headline numbers, with no checklist once every step is done", async () => {
    await setup([]);
    expect(document.querySelector("h1")!.textContent).toMatch(/Good|Working/);
    expect(document.querySelector(".lede")!.textContent).toBe("You have dictated 250 words today.");
    const stats = [...document.querySelectorAll(".stat")].map((s) => s.textContent);
    expect(stats).toEqual([
      `Words this week${(1800).toLocaleString()}`,
      "Speaking speed142wpm",
      "Streak4days",
      "Time saved210min",
    ]);
    expect(document.querySelector(".checklist")).toBeNull();
  });

  it("shows the checklist again when a step is no longer done, and hides it once it is", async () => {
    const page = await setup([]);
    expect(document.querySelector(".checklist")).toBeNull();
    ctx.api.getStatus.mockResolvedValue(status({ platform: "macos", shortcuts: false }));
    await page.show();
    expect(document.querySelector(".checklist h2")!.textContent).toBe("Ready when you are");
    expect(document.querySelectorAll(".step.done").length).toBe(2);
    ctx.api.getStatus.mockResolvedValue(status({ platform: "macos" }));
    await page.show();
    expect(document.querySelector(".checklist")).toBeNull();
  });

  it("names the shortcut while a step is left", async () => {
    ctx.api.getStatus.mockResolvedValue(status({ rewrite_reachable: false }));
    await setup([]);
    expect(document.querySelector(".checklist h2")!.textContent).toBe("Getting started");
    expect(document.querySelector("kbd")!.textContent).toBe("Ctrl+Meta+Space");
  });

  it("guides a new user and explains Wayland", async () => {
    ctx.api.getInsights.mockResolvedValue(insights({ today_words: 0, streak: 1 }));
    ctx.api.getStatus.mockResolvedValue(
      status({ speech_ready: false, rewrite_reachable: false, wayland: true, shortcuts: false }),
    );
    await setup([]);
    expect(document.querySelector(".lede")!.textContent).toBe(
      "Download a speech model below, then start talking.",
    );
    expect(document.querySelector(".stats")!.textContent).toContain("1day");
    expect(document.querySelector(".checklist h2")!.textContent).toBe("Getting started");
    expect(document.querySelectorAll(".step.done").length).toBe(0);
    expect(document.querySelector(".checklist")!.textContent).toContain("speechify --toggle");
    byText<HTMLButtonElement>(document, "button", "Choose a model").click();
    byText<HTMLButtonElement>(document, "button", "Set up").click();
    expect(ctx.navigate).toHaveBeenCalledWith("models");
    expect(ctx.navigate).toHaveBeenCalledTimes(2);
  });

  it("asks a Mac user for Accessibility access when shortcuts cannot be read", async () => {
    ctx.api.getStatus.mockResolvedValue(status({ platform: "macos", shortcuts: false }));
    await setup([]);
    const checklist = document.querySelector(".checklist")!.textContent!;
    expect(checklist).toContain("Let Speechify see your shortcut");
    expect(checklist).toContain("Privacy & Security › Accessibility");
    expect(checklist).not.toContain("Wayland");
  });

  it("points to the bar when the keyboard cannot be read on Linux outside Wayland", async () => {
    ctx.api.getStatus.mockResolvedValue(
      status({ platform: "linux", wayland: false, shortcuts: false }),
    );
    await setup([]);
    const checklist = document.querySelector(".checklist")!.textContent!;
    expect(checklist).toContain("Speechify cannot read the keyboard on this system");
    expect(checklist).toContain("speechify --toggle");
    expect(checklist).not.toContain("Accessibility");
  });

  it("points a new user without shortcuts to the bar", async () => {
    ctx.api.getInsights.mockResolvedValue(insights({ today_words: 0 }));
    ctx.api.getStatus.mockResolvedValue(status({ wayland: true, shortcuts: false }));
    await setup([]);
    expect(document.querySelector(".lede")!.textContent).toBe(
      "Click the small bar at the bottom of the screen and start talking.",
    );
  });

  it("tells a new user with working shortcuts to hold them", async () => {
    ctx.api.getInsights.mockResolvedValue(insights({ today_words: 0 }));
    await setup([]);
    expect(document.querySelector(".lede")!.textContent).toBe(
      "Hold your shortcut anywhere and start talking.",
    );
  });
});

describe("history", () => {
  it("groups dictations by day with the details of each", async () => {
    await setup();
    const days = [...document.querySelectorAll(".day h3")].map((el) => el.textContent);
    expect(days.slice(0, 2)).toEqual(["Today", "Yesterday"]);
    expect(days).toHaveLength(3);
    const [first, second, third] = entries();
    expect(first!.querySelector(".entry-app")!.textContent).toBe("Slack");
    const chips = (entry: Element) =>
      [...entry.querySelectorAll(".chip")].map((el) => el.textContent);
    expect(chips(first!)).toEqual(["Work", "Language model", "Command"]);
    expect(chips(second!)).toContain("Language model answer not used");
    expect(chips(third!)).toContain("Language model");
    expect(chips(entries()[3]!)).toContain("Not tidied by language model");
    expect(second!.querySelector(".entry-app")!.textContent).toBe("Unknown app");
    expect(third!.classList.contains("flagged")).toBe(true);
    expect(action(first!, "play")).not.toBeNull();
    expect(action(second!, "play")).toBeNull();
    expect(document.querySelector<HTMLButtonElement>(".more")!.hidden).toBe(true);
    expect(first!.querySelector(".entry-wait")!.textContent).toBe("0.60 s");
    expect(first!.querySelector(".entry-timing")).toBeNull();
  });

  it("keeps the timing breakdown in the details", async () => {
    await setup([
      dictation({
        trace: [
          { stage: "speech", at_ms: 0, ms: 250 },
          { stage: "model", at_ms: 250, ms: 690, model: { prompt_ms: 600, answer_ms: 80 } },
          { stage: "cleanup", at_ms: 250, ms: 700 },
          { stage: "paste", at_ms: 950, ms: 50 },
        ],
      }),
    ]);
    const row = entries()[0]!;
    expect(row.querySelector(".entry-wait")!.textContent).toBe("1.00 s");
    expect(row.textContent).not.toContain("clean-up 700 ms");
    action(row, "details").click();
    const detail = entries()[0]!.querySelector(".detail")!.textContent;
    expect(detail).toContain("Wait0.25 s + 0.70 s + 0.05 s = 1.00 s");
    expect(detail).toContain("Stepsspeech 250 ms → clean-up 700 ms → paste 50 ms");
    expect(detail).toContain("Language modelprompt 600 ms, answer 80 ms");
  });

  it("expands to show what was heard and how it was made", async () => {
    await setup();
    const toggle = action(entries()[0]!, "details");
    toggle.focus();
    toggle.click();
    const open = entries()[0]!;
    expect(action(open, "details").getAttribute("aria-expanded")).toBe("true");
    expect(document.activeElement).toBe(action(open, "details"));
    const detail = open.querySelector(".detail")!.textContent;
    expect(detail).toContain("um hello there");
    expect(detail).toContain("Wait0.32 s + 0.21 s + 0.07 s = 0.60 s");
    expect(detail).not.toContain("Steps");
    expect(detail).toContain("Clean-upWritten by the language model (qwen2.5:1.5b)");
    expect(detail).toContain("Speech modelWhisper turbo");
    expect(detail).toContain("Typed into the app");
    expect(detail).not.toContain("Teacher");

    action(entries()[1]!, "details").click();
    const second = entries()[1]!.querySelector(".detail")!.textContent;
    expect(second).toContain("Second, by the teacher.");
    expect(second).toContain("The language model was asked, but its answer was not used");

    action(entries()[2]!, "details").click();
    const third = entries()[2]!.querySelector(".detail")!.textContent;
    expect(third).toContain("Clean-upTidied by the language model (qwen2.5:1.5b)");

    action(entries()[0]!, "details").click();
    expect(entries()[0]!.querySelector(".detail")).toBeNull();
  });

  it("copies and reports copy failures", async () => {
    await setup();
    action(entries()[0]!, "copy").click();
    await settle();
    expect(ctx.api.copyText).toHaveBeenCalledWith("First.");
    expect(toasts()).toContain("Copied");
    ctx.api.copyText.mockRejectedValueOnce("Clipboard is busy.");
    action(entries()[0]!, "copy").click();
    await settle();
    expect(toasts()).toContain("Clipboard is busy.");
  });

  it("plays recordings one at a time", async () => {
    const play = vi.spyOn(HTMLMediaElement.prototype, "play").mockResolvedValue();
    const pause = vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => undefined);
    ctx.api.dictationAudio.mockResolvedValue("data:audio/wav;base64,AAAA");
    await setup();
    action(entries()[0]!, "play").click();
    await settle();
    expect(ctx.api.dictationAudio).toHaveBeenCalledWith(1);
    expect(play).toHaveBeenCalledOnce();
    expect(pause).not.toHaveBeenCalled();
    action(entries()[0]!, "play").click();
    await settle();
    expect(pause).toHaveBeenCalledOnce();

    ctx.api.dictationAudio.mockResolvedValueOnce("");
    action(entries()[0]!, "play").click();
    await settle();
    expect(toasts()).toContain("This recording is no longer available.");

    play.mockRejectedValueOnce(new Error("Cannot play this file."));
    action(entries()[0]!, "play").click();
    await settle();
    expect(toasts()).toContain("Cannot play this file.");
  });

  it("flags and unflags", async () => {
    await setup();
    action(entries()[0]!, "flag").click();
    await settle();
    expect(ctx.api.flagDictation).toHaveBeenCalledWith(1, true);
    expect(action(entries()[0]!, "flag").getAttribute("aria-pressed")).toBe("true");
    expect(entries()[0]!.querySelector(".chip.warn")!.textContent).toBe("Flagged");
    ctx.api.flagDictation.mockRejectedValueOnce("Could not flag.");
    action(entries()[0]!, "flag").click();
    await settle();
    expect(toasts()).toContain("Could not flag.");
    expect(action(entries()[0]!, "flag").getAttribute("aria-label")).toBe("Unflag");
  });

  it("edits a dictation and reports what was learned", async () => {
    await setup();
    const edit = action(entries()[0]!, "edit");
    edit.focus();
    edit.click();
    await settle();
    const area = document.querySelector<HTMLTextAreaElement>(".entry-edit")!;
    expect(document.activeElement).toBe(area);
    area.value = "  First, fixed. ";
    ctx.api.editDictation.mockResolvedValueOnce([
      { from: "jason", to: "JSON" },
      { from: "a", to: "b" },
    ]);
    const save = byText<HTMLButtonElement>(document, "button", "Save");
    save.focus();
    save.click();
    await settle();
    expect(ctx.api.editDictation).toHaveBeenCalledWith(1, "First, fixed.");
    expect(toasts()).toContain("Learned: jason → JSON, a → b");
    expect(entries()[0]!.querySelector(".entry-text")!.textContent).toBe("First, fixed.");
    expect(document.activeElement).toBe(action(entries()[0]!, "edit"));

    action(entries()[1]!, "edit").click();
    byText<HTMLButtonElement>(document, "button", "Save").click();
    await settle();
    expect(toasts()).toContain("Correction saved");
  });

  it("keeps the editor open when saving fails, and cancels", async () => {
    await setup();
    action(entries()[0]!, "edit").click();
    ctx.api.editDictation.mockRejectedValueOnce("Text cannot be empty.");
    byText<HTMLButtonElement>(document, "button", "Save").click();
    await settle();
    expect(toasts()).toContain("Text cannot be empty.");
    expect(document.querySelector(".entry-edit")).not.toBeNull();
    byText<HTMLButtonElement>(document, "button", "Cancel").click();
    expect(document.querySelector(".entry-edit")).toBeNull();
  });

  it("waits for an edit to finish before refreshing", async () => {
    await setup();
    action(entries()[0]!, "edit").click();
    ctx.api.history.mockResolvedValue([dictation({ id: 9, text: "New one." })]);
    ctx.emit("historyChanged");
    await settle();
    expect(document.querySelector(".entry-edit")).not.toBeNull();
    byText<HTMLButtonElement>(document, "button", "Cancel").click();
    await settle();
    expect(entries().map((e) => e.querySelector(".entry-text")!.textContent)).toEqual(["New one."]);

    ctx.api.history.mockRejectedValueOnce("History is unavailable.");
    ctx.emit("historyChanged");
    await settle();
    expect(toasts()).toContain("History is unavailable.");
  });

  it("deletes one dictation or, after confirming, all of them", async () => {
    await setup();
    action(entries()[0]!, "delete").click();
    await settle();
    expect(ctx.api.deleteDictations).toHaveBeenCalledWith([1]);
    expect(entries()).toHaveLength(3);
    ctx.api.deleteDictations.mockRejectedValueOnce("Could not delete.");
    action(entries()[0]!, "delete").click();
    await settle();
    expect(toasts()).toContain("Could not delete.");

    const clear = byText<HTMLButtonElement>(document, "button", "Clear history");
    clear.click();
    ctx.api.history.mockResolvedValue([]);
    clear.click();
    await settle();
    expect(ctx.api.deleteDictations).toHaveBeenLastCalledWith(null);
    expect(document.querySelector(".empty-title")!.textContent).toBe("Nothing here yet");

    ctx.api.deleteDictations.mockRejectedValueOnce("Could not clear.");
    clear.click();
    clear.click();
    await settle();
    expect(toasts()).toContain("Could not clear.");
  });

  it("searches after a pause and pages through results", async () => {
    vi.useFakeTimers();
    const page = Array.from({ length: 50 }, (_, i) => dictation({ id: 100 + i }));
    await setup(page);
    expect(document.querySelector<HTMLButtonElement>(".more")!.hidden).toBe(false);
    ctx.api.history.mockResolvedValueOnce([dictation({ id: 999, text: "Last." })]);
    document.querySelector<HTMLButtonElement>(".more")!.click();
    await settle();
    expect(ctx.api.history).toHaveBeenLastCalledWith("", 50, 50);
    expect(entries()).toHaveLength(51);
    expect(document.querySelector<HTMLButtonElement>(".more")!.hidden).toBe(true);

    ctx.api.history.mockResolvedValue([]);
    type(byLabel<HTMLInputElement>(document, "Search history"), "  milk ");
    vi.advanceTimersByTime(249);
    expect(ctx.api.history).toHaveBeenCalledTimes(2);
    vi.advanceTimersByTime(1);
    await settle();
    expect(ctx.api.history).toHaveBeenLastCalledWith("milk", 50, 0);
    expect(document.querySelector(".empty")!.textContent).toContain("“milk”");
  });

  it("shows, copies and edits the correction after a reload", async () => {
    await setup([dictation({ id: 5, text: "See you at for.", edited: "See you at four." })]);
    const entry = entries()[0]!;
    expect(entry.querySelector(".entry-text")!.textContent).toBe("See you at four.");
    action(entry, "copy").click();
    await settle();
    expect(ctx.api.copyText).toHaveBeenCalledWith("See you at four.");
    action(entries()[0]!, "details").click();
    const detail = entries()[0]!.querySelector(".detail")!.textContent;
    expect(detail).toContain("TypedSee you at for.");
    expect(detail).toContain("CorrectedSee you at four.");
    action(entries()[0]!, "edit").click();
    expect(document.querySelector<HTMLTextAreaElement>(".entry-edit")!.value).toBe(
      "See you at four.",
    );
  });

  it("keeps a half-typed correction when the row redraws", async () => {
    await setup();
    action(entries()[0]!, "edit").click();
    const area = document.querySelector<HTMLTextAreaElement>(".entry-edit")!;
    type(area, "First, half fixed");
    action(entries()[0]!, "details").click();
    expect(document.querySelector<HTMLTextAreaElement>(".entry-edit")!.value).toBe(
      "First, half fixed",
    );
    action(entries()[1]!, "edit").click();
    expect(document.querySelectorAll(".entry-edit")).toHaveLength(1);
    expect(entries()[0]!.querySelector(".entry-text")!.textContent).toBe("First.");
  });

  it("lets a late save finish without closing the edit opened since", async () => {
    await setup();
    let finish: (learned: never[]) => void = () => {};
    ctx.api.editDictation.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    action(entries()[0]!, "edit").click();
    type(document.querySelector<HTMLTextAreaElement>(".entry-edit")!, "First, fixed.");
    byText<HTMLButtonElement>(document, "button", "Save").click();
    byText<HTMLButtonElement>(document, "button", "Cancel").click();
    action(entries()[1]!, "edit").click();
    finish([]);
    await settle();
    expect(entries()[1]!.querySelector(".entry-edit")).not.toBeNull();
    expect(entries()[0]!.querySelector(".entry-text")!.textContent).toBe("First, fixed.");
  });

  it("leaves a reopened editor alone when an earlier save finishes", async () => {
    await setup();
    let finish: (learned: never[]) => void = () => {};
    ctx.api.editDictation.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    action(entries()[0]!, "edit").click();
    byText<HTMLButtonElement>(document, "button", "Save").click();
    byText<HTMLButtonElement>(document, "button", "Cancel").click();
    action(entries()[0]!, "edit").click();
    type(document.querySelector<HTMLTextAreaElement>(".entry-edit")!, "Typing again");
    finish([]);
    await settle();
    expect(document.querySelector<HTMLTextAreaElement>(".entry-edit")!.value).toBe("Typing again");
  });

  it("reloads pending history when the dictation being corrected is deleted", async () => {
    await setup();
    let finish!: (learned: never[]) => void;
    ctx.api.editDictation.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    action(entries()[0]!, "edit").click();
    byText<HTMLButtonElement>(document, "button", "Save").click();
    ctx.api.history.mockResolvedValueOnce([dictation({ id: 9, text: "New arrival." })]);
    ctx.emit("historyChanged");
    action(entries()[0]!, "delete").click();
    await settle();
    expect(entries().map((entry) => entry.querySelector(".entry-text")!.textContent)).toEqual([
      "New arrival.",
    ]);
    finish([]);
    await settle();
    expect(document.querySelector(".entry-edit")).toBeNull();
    expect(document.querySelector("[role=alert]")).toBeNull();
  });

  it("ends an edit when a search no longer lists its dictation", async () => {
    vi.useFakeTimers();
    await setup();
    action(entries()[0]!, "edit").click();
    ctx.api.history.mockResolvedValueOnce([dictation({ id: 9, text: "Something else." })]);
    type(byLabel<HTMLInputElement>(document, "Search history"), "else");
    vi.advanceTimersByTime(250);
    await settle();
    expect(document.querySelector(".entry-edit")).toBeNull();
    ctx.api.history.mockResolvedValueOnce([dictation({ id: 10, text: "Fresh." })]);
    ctx.emit("historyChanged");
    await settle();
    expect(entries()[0]!.querySelector(".entry-text")!.textContent).toBe("Fresh.");
  });

  it("says when a search or the next page fails, keeping what is shown", async () => {
    vi.useFakeTimers();
    await setup(Array.from({ length: 50 }, (_, i) => dictation({ id: 100 + i })));
    ctx.api.history.mockRejectedValueOnce("The database is locked.");
    document.querySelector<HTMLButtonElement>(".more")!.click();
    await settle();
    expect(toasts()).toContain("The database is locked.");
    expect(entries()).toHaveLength(50);
    ctx.api.history.mockRejectedValueOnce("Still locked.");
    type(byLabel<HTMLInputElement>(document, "Search history"), "milk");
    vi.advanceTimersByTime(250);
    await settle();
    expect(toasts()).toContain("Still locked.");
    expect(entries()).toHaveLength(50);
  });

  it("flags once per click, setting the value that was asked for", async () => {
    await setup();
    let finish: () => void = () => {};
    ctx.api.flagDictation.mockReturnValueOnce(new Promise<void>((resolve) => (finish = resolve)));
    action(entries()[0]!, "flag").click();
    action(entries()[0]!, "flag").click();
    finish();
    await settle();
    expect(ctx.api.flagDictation).toHaveBeenCalledOnce();
    expect(action(entries()[0]!, "flag").getAttribute("aria-pressed")).toBe("true");
  });

  it("does not redraw a flagged row that a refresh has removed", async () => {
    await setup();
    let finish: () => void = () => {};
    ctx.api.flagDictation.mockReturnValueOnce(new Promise<void>((resolve) => (finish = resolve)));
    action(entries()[0]!, "flag").click();
    ctx.api.history.mockResolvedValueOnce([dictation({ id: 9, text: "Only this." })]);
    ctx.emit("historyChanged");
    await settle();
    finish();
    await settle();
    expect(entries().map((e) => e.querySelector(".entry-text")!.textContent)).toEqual([
      "Only this.",
    ]);
  });

  it("ignores results of an older search", async () => {
    await setup([]);
    let first = (_: Dictation[]) => undefined as unknown;
    ctx.api.history.mockImplementationOnce(() => new Promise((resolve) => (first = resolve)));
    ctx.api.history.mockResolvedValueOnce([dictation({ id: 7, text: "Newest." })]);
    ctx.emit("historyChanged");
    ctx.emit("historyChanged");
    await settle();
    first([dictation({ id: 6, text: "Stale." })]);
    await settle();
    expect(entries().map((e) => e.querySelector(".entry-text")!.textContent)).toEqual(["Newest."]);
  });
});
