import { desktopStatus, expect, test } from "../support/test.ts";
import { openPage, tryFormat, waitForSavedSettings } from "../support/ui.ts";

test.describe("Settings", () => {
  test("switches the theme and keeps it after reopening", async ({ page }) => {
    await test.step("Choose the Dark theme", async () => {
      await openPage(page, "Settings");
      await page.getByLabel("Theme", { exact: true }).selectOption("dark");
      await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    });

    await test.step("Reload and check the saved theme", async () => {
      await page.reload();
      await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
      await openPage(page, "Settings");
      await expect(page.getByLabel("Theme", { exact: true })).toHaveValue("dark");
    });
  });

  test("uses the selected spelling in the Style preview", async ({ page }) => {
    await test.step("Preview the default spelling", async () => {
      await tryFormat(page, "i love the color of this organization");
      await expect(page.locator(".try-output")).toHaveText(
        "I love the colour of this organisation.",
      );
    });

    await test.step("Save American spelling and type another phrase", async () => {
      await page.getByLabel("Spelling", { exact: true }).selectOption("american");
      await expect(page.getByText("Saved", { exact: true })).toBeVisible();
      await page.getByLabel("You say").fill("the color of this organization is blue");
      await expect(page.locator(".try-output")).toHaveText(
        "The color of this organization is blue.",
      );
    });
  });
});

test.describe("Dictation preferences", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "get_status")
          return { value: desktopStatus({ microphones: ["Desk mic"] }) };
        if (command === "pause_shortcuts") return { value: null };
      },
    },
  });

  test("records a double tap, cancels a replacement, and clears the shortcut", async ({ page }) => {
    await openPage(page, "Settings");
    const shortcut = page
      .locator(".field")
      .filter({ has: page.getByText("Hands-free", { exact: true }) });
    const record = shortcut.getByRole("button", { name: "Hands-free", exact: true });
    const keys = shortcut.locator(".shortcut-keys");
    await record.click();
    await expect(keys).toHaveText("Listening…");
    await page.keyboard.press("Alt+F8");
    await page.keyboard.press("Alt+F8");
    await expect(keys).toHaveText(/Alt.*F8.*twice/);
    await expect(page.getByText("Saved", { exact: true })).toBeVisible();

    await page.reload();
    await openPage(page, "Settings");
    await expect(keys).toHaveText(/Alt.*F8.*twice/);
    await record.click();
    await expect(keys).toHaveText("Listening…");
    await record.click();
    await expect(keys).toHaveText(/Alt.*F8.*twice/);
    await shortcut.getByRole("button", { name: "Clear Hands-free" }).click();
    await expect(keys).toHaveText("Off");
    await waitForSavedSettings(page, { hotkeys: { hands_free: "" } });
    await page.reload();
    await openPage(page, "Settings");
    await expect(keys).toHaveText("Off");
  });

  test("records a held shortcut once and keeps it when an unfinished replacement loses focus", async ({
    page,
  }) => {
    await page.clock.install();
    await openPage(page, "Settings");
    const shortcut = page
      .locator(".field")
      .filter({ has: page.getByText("Hands-free", { exact: true }) });
    const record = shortcut.getByRole("button", { name: "Hands-free", exact: true });
    const keys = shortcut.locator(".shortcut-keys");
    await record.click();
    await page.keyboard.down("Alt");
    await page.keyboard.down("j");
    await page.keyboard.down("j");
    await page.clock.fastForward(550);
    await page.keyboard.up("j");
    await page.keyboard.up("Alt");
    await expect(keys).toHaveText("AltJ");
    await waitForSavedSettings(page, { hotkeys: { hands_free: "Alt+J" } });
    await record.click();
    await expect(keys).toHaveText("Listening…");
    await page.getByLabel("Microphone").focus();
    await expect(keys).toHaveText("AltJ");
  });

  test("keeps input, feedback and recording preferences after reopening", async ({ page }) => {
    await openPage(page, "Settings");
    const microphone = page.getByLabel("Microphone");
    const language = page.getByLabel("Language", { exact: true });
    const retention = page.getByLabel("History", { exact: true });
    const reviewed = page.getByLabel("Reviewed recordings", { exact: true });
    const changed: { name: string; key: string; checked: boolean }[] = [];
    await microphone.selectOption("Desk mic");
    await language.selectOption("hi");
    await retention.selectOption("day");
    await reviewed.selectOption("week");
    for (const [name, key] of [
      ["Say “press enter” to send", "press_enter"],
      ["Learn from my corrections", "auto_learn"],
      ["Play sounds", "sounds"],
      ["Mute other audio", "mute_while_dictating"],
      ["Always show the bar", "show_bar_always"],
      ["Open at login", "launch_at_login"],
      ["Keep recordings", "keep_audio"],
    ] as const) {
      const control = page.getByRole("switch", { name, exact: true });
      const checked = !(await control.isChecked());
      await control.setChecked(checked);
      changed.push({ name, key, checked });
    }
    await waitForSavedSettings(page, {
      microphone: "Desk mic",
      speech: { language: "hi" },
      retention: "day",
      reviewed_audio: "week",
      ...Object.fromEntries(changed.map(({ key, checked }) => [key, checked])),
    });

    await page.reload();
    await openPage(page, "Settings");
    await expect(microphone).toHaveValue("Desk mic");
    await expect(language).toHaveValue("hi");
    await expect(retention).toHaveValue("day");
    await expect(reviewed).toHaveValue("week");
    for (const { name, checked } of changed) {
      await expect(page.getByRole("switch", { name, exact: true })).toBeChecked({ checked });
    }
  });
});

const removableMicrophone = test.extend<{ microphones: string[] }>({
  microphones: async ({}, use) => use(["Desk mic"]),
  mockCommand: async ({ microphones }, use) => {
    await use({
      reply(command) {
        if (command === "get_status") return { value: desktopStatus({ microphones }) };
      },
    });
  },
});

removableMicrophone(
  "Settings retains the saved microphone when the device is disconnected",
  async ({ page, microphones }) => {
    await openPage(page, "Settings");
    const microphone = page.getByLabel("Microphone");
    await microphone.selectOption("Desk mic");
    await waitForSavedSettings(page, { microphone: "Desk mic" });
    microphones.length = 0;
    await page.reload();
    await openPage(page, "Settings");
    await expect(microphone).toHaveValue("Desk mic");
    await microphone.selectOption({ label: "System default" });
    await waitForSavedSettings(page, { microphone: "" });
  },
);

test("Preferences remain saved if the window cannot apply a theme change", async ({ page }) => {
  await openPage(page, "Settings");
  const theme = page.getByLabel("Theme");
  await expect(theme).toBeVisible();
  await page.evaluate(() => {
    Object.defineProperty(document.documentElement, "dataset", {
      get() {
        throw new DOMException("The window could not apply its appearance.");
      },
    });
  });
  await Promise.all([
    page.waitForEvent(
      "console",
      (message) =>
        message.type() === "error" &&
        message.text().includes("The window could not apply its appearance."),
    ),
    theme.selectOption("dark"),
  ]);
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();
  await expect(theme).toHaveValue("dark");
  await waitForSavedSettings(page, { theme: "dark" });
  await page.reload();
  await openPage(page, "Settings");
  await expect(theme).toHaveValue("dark");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
});

const testDesktopMaintenance = test.extend<{ installAttempt: { count: number } }>({
  installAttempt: async ({}, use) => use({ count: 0 }),
  mockCommand: async ({ installAttempt }, use) => {
    let exports = 0;
    let checks = 0;
    await use({
      reply(command) {
        switch (command) {
          case "get_status":
            return { value: desktopStatus({ updates: true }) };
          case "export_diagnostics":
            return ++exports === 1
              ? { error: "Could not save diagnostics." }
              : { value: "/Downloads/speechify-diagnostics.zip" };
          case "check_update":
            checks += 1;
            if (checks === 1) return { error: "Update server unavailable." };
            return { value: checks === 2 ? null : { version: "0.2.0", notes: "A new release" } };
          case "install_update":
            return ++installAttempt.count === 1
              ? { error: "The update did not download." }
              : { value: null };
        }
      },
    });
  },
});

testDesktopMaintenance.describe("Desktop maintenance", () => {
  testDesktopMaintenance(
    "shows where diagnostics were exported after a failed attempt",
    async ({ page }) => {
      await openPage(page, "Settings");
      const download = page.getByRole("button", { name: "Download diagnostics" });
      await download.click();
      await expect(page.getByText("Could not save diagnostics.")).toBeVisible();
      await download.click();
      await expect(page.getByText("/Downloads/speechify-diagnostics.zip")).toBeVisible();
    },
  );

  testDesktopMaintenance(
    "recovers from failed update checks and installs",
    async ({ page, installAttempt }) => {
      await openPage(page, "Settings");
      await expect(page.getByText("Update server unavailable.")).toBeVisible();
      await page.getByRole("button", { name: "Try again" }).click();
      await expect(page.getByText("Speechify is up to date.")).toBeVisible();
      await page.getByRole("button", { name: "Check again" }).click();
      await expect(page.getByText("Speechify 0.2.0 is available.")).toBeVisible();
      await page.getByRole("button", { name: "Install and restart" }).click();
      await expect(page.getByText("The update did not download.")).toBeVisible();
      await page.getByRole("button", { name: "Try again" }).click();
      await expect.poll(() => installAttempt.count).toBe(2);
      await expect(
        page.getByText("Installing the update. Speechify will restart by itself."),
      ).toBeVisible();
    },
  );
});

test.describe("Settings save errors", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "save_settings") return { error: "Could not write settings to disk." };
      },
    },
  });

  test("explains a rejected setting and restores the saved value", async ({ page }) => {
    await openPage(page, "Settings");
    const sounds = page.getByRole("switch", { name: "Play sounds" });
    await expect(sounds).not.toBeChecked();
    await sounds.click();
    await expect(
      page.getByText("Could not write settings to disk.", { exact: true }).first(),
    ).toBeVisible();
    await expect(sounds).not.toBeChecked();

    await page.reload();
    await openPage(page, "Settings");
    await expect(sounds).not.toBeChecked();
  });
});
