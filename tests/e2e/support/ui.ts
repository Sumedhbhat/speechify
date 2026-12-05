import type { Page } from "@playwright/test";
import type {
  Bar,
  Dictation,
  Progress,
  Settings,
  TeacherFinished,
} from "../../../packages/ui/src/shared/api.ts";
import { expect } from "./test.ts";

interface DesktopEvents {
  bar: Bar;
  "model-progress": Progress;
  "rewrite-progress": Progress;
  "history-changed": null;
  "bar-hover": boolean;
  "teacher-finished": TeacherFinished;
  level: number;
}

interface TestDictation extends Partial<
  Pick<Dictation, "command" | "rewritten" | "rewrite_model" | "trace" | "rewrite_ms">
> {
  text: string;
  minutes_ago?: number;
}

declare global {
  interface Window {
    speechifyTestReplyCount(command: string, text?: string): number;
    emitSpeechifyTestEvent(name: string, payload: unknown): Promise<void>;
    invokeSpeechifyTest(command: "get_settings"): Promise<{ value: Settings } | { error: string }>;
    invokeSpeechifyTest(
      command: "add_test_dictations",
      args: { entries: TestDictation[] },
    ): Promise<{ value: null } | { error: string }>;
    invokeSpeechifyTest(
      command: "record_test_review",
      args: { id: number; heard: string; written: string; word_error_rate: number },
    ): Promise<{ value: null } | { error: string }>;
    invokeSpeechifyTest(
      command: "history",
      args: { search: string; limit: number; offset: number },
    ): Promise<{ value: Dictation[] } | { error: string }>;
  }
}

export async function deliverDesktopReply(
  page: Page,
  command: string,
  release: () => void,
  text?: string,
): Promise<void> {
  const count = () =>
    page.evaluate(({ command, text }) => window.speechifyTestReplyCount(command, text), {
      command,
      text,
    });
  const before = await count();
  release();
  await expect.poll(count).toBeGreaterThan(before);
}

export async function addTestDictations(page: Page, entries: TestDictation[]): Promise<void> {
  const reply = await page.evaluate(
    (entries) => window.invokeSpeechifyTest("add_test_dictations", { entries }),
    entries,
  );
  if ("error" in reply) throw new Error(reply.error);
  await emitDesktopEvent(page, "history-changed", null);
}

export async function emitDesktopEvent<Name extends keyof DesktopEvents>(
  page: Page,
  name: Name,
  payload: DesktopEvents[Name],
): Promise<void> {
  await page.evaluate(({ name, payload }) => window.emitSpeechifyTestEvent(name, payload), {
    name,
    payload,
  });
}

export async function openPage(page: Page, name: string): Promise<void> {
  const link = page.getByRole("button", { name, exact: true }).and(page.locator(".nav-link"));
  await link.click();
  await expect(link).toHaveAttribute("aria-current", "page");
}

export async function waitForSavedSettings(
  page: Page,
  expected: { [Key in keyof Settings]?: Partial<Settings[Key]> },
): Promise<void> {
  await expect
    .poll(() => page.evaluate(() => window.invokeSpeechifyTest("get_settings")), {
      message: "The settings have been saved to the library",
    })
    .toMatchObject({ value: expected });
}

export function entry(page: Page, text: string) {
  return page.locator(".history .entry").filter({
    has: page.locator(".entry-text").filter({ hasText: text }),
  });
}

export function word(page: Page, term: string) {
  return page.locator(".items .item").filter({
    has: page.getByText(term, { exact: true }).and(page.locator("strong")),
  });
}

export async function tryFormat(page: Page, dictation: string): Promise<void> {
  await openPage(page, "Style");
  await page.getByLabel("You say").fill(dictation);
}
