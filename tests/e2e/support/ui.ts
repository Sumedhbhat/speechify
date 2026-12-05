import type { Page } from "@playwright/test";
import type {
  Bar,
  Progress,
  Settings,
  TeacherReport,
} from "../../../packages/ui/src/shared/api.ts";
import { expect } from "./test.ts";

interface DesktopEvents {
  bar: Bar;
  "model-progress": Progress;
  "rewrite-progress": Progress;
  "history-changed": null;
  "teacher-finished": { report: TeacherReport | null; error: string };
}

declare global {
  interface Window {
    emitSpeechifyTestEvent(name: string, payload: unknown): Promise<void>;
    invokeSpeechifyTest(command: "get_settings"): Promise<{ value: Settings } | { error: string }>;
  }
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
