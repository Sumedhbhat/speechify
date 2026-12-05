import type { Page } from "@playwright/test";
import { expect } from "./test.ts";

export async function openPage(page: Page, name: string): Promise<void> {
  const link = page.getByRole("button", { name, exact: true }).and(page.locator(".nav-link"));
  await link.click();
  await expect(link).toHaveAttribute("aria-current", "page");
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
