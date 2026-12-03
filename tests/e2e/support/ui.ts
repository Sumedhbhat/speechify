import { $, browser, expect } from "@wdio/globals";

export async function openPage(id: string): Promise<void> {
  const link = $(`.nav-link[data-page="${id}"]`);
  await link.click();
  await expect(link).toHaveAttribute("aria-current", "page");
}

export async function field(label: string) {
  const id = await $(`label=${label}`).getAttribute("for");
  return $(`[id="${id}"]`);
}

export async function choose(label: string, value: string): Promise<void> {
  const select = await field(label);
  await browser.execute(
    (element, option) => {
      const control = element as unknown as HTMLSelectElement;
      control.value = option;
      control.dispatchEvent(new Event("change", { bubbles: true }));
    },
    select,
    value,
  );
  await expect(select).toHaveValue(value);
}

export function entry(text: string) {
  return $(
    `//li[contains(@class, "entry")][.//p[contains(@class, "entry-text")][contains(., ${JSON.stringify(text)})]]`,
  );
}

export async function typeInto(selector: string, text: string): Promise<void> {
  const input = $(selector);
  await input.clearValue();
  await input.setValue(text);
}

export async function tryFormat(said: string): Promise<void> {
  await openPage("style");
  await typeInto("#try-text", said);
}
