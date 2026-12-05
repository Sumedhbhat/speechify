import { desktopStatus, expect, test } from "../support/test.ts";
import { openPage, waitForSavedSettings } from "../support/ui.ts";

test.describe("Wayland onboarding", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "get_status") {
          return { value: desktopStatus({ speech_ready: false, shortcuts: false, wayland: true }) };
        }
        if (command === "models") return { value: [] };
      },
    },
  });

  test("guides a fresh install to a speech model and explains the shortcut alternative", async ({
    page,
  }) => {
    await expect(page.getByRole("complementary").getByRole("status")).toHaveText(
      "Choose a speech model",
    );
    await page.getByRole("button", { name: "Clear history" }).click();
    await page.getByRole("button", { name: "Click again to delete everything" }).click();
    await expect(page.getByText("Nothing here yet")).toBeVisible();
    await page.clock.setFixedTime(new Date(2026, 0, 10, 2));
    await openPage(page, "Home");
    await expect(page.getByRole("heading", { name: "Working late" })).toBeVisible();
    await expect(
      page.getByText("Download a speech model below, then start talking."),
    ).toBeVisible();
    await expect(page.getByText("speechify --toggle", { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Choose a model" }).click();
    await expect(page.getByRole("heading", { name: "Speech models" })).toBeVisible();
    await openPage(page, "Settings");
    await expect(page.getByText(/^Global shortcuts are not available on Wayland/)).toBeVisible();
  });
});

test.describe("macOS onboarding", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "pause_shortcuts") return { value: null };
        if (command === "get_status") {
          return {
            value: desktopStatus({ platform: "macos", shortcuts: false, rewrite_reachable: true }),
          };
        }
      },
    },
  });

  test("gives Accessibility instructions when dictation is ready but shortcuts are unavailable", async ({
    page,
  }) => {
    await page.getByRole("button", { name: "Clear history" }).click();
    await page.getByRole("button", { name: "Click again to delete everything" }).click();
    await expect(page.getByText("Nothing here yet")).toBeVisible();
    await page.clock.setFixedTime(new Date(2026, 0, 10, 8));
    await openPage(page, "Home");
    await expect(page.getByRole("heading", { name: "Good morning" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Ready when you are" })).toBeVisible();
    await expect(
      page.getByText(/^Click the small bar at the bottom of the screen and start talking/),
    ).toBeVisible();
    await expect(page.getByText(/^Enable Speechify under System Settings/)).toBeVisible();
    await openPage(page, "Settings");
    await expect(page.getByText(/^Speechify cannot see your keyboard yet/)).toContainText(
      "Accessibility",
    );
    const record = page.getByRole("button", { name: "Hands-free", exact: true });
    await page.clock.install();
    await record.click();
    await page.keyboard.press("F8");
    await page.clock.fastForward(600);
    await waitForSavedSettings(page, { hotkeys: { hands_free: "F8" } });
  });
});

test.describe("Windows onboarding", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "get_status") {
          return { value: desktopStatus({ platform: "windows", shortcuts: false }) };
        }
      },
    },
  });

  test("offers the dictation bar and system shortcuts if keyboard access is unavailable", async ({
    page,
  }) => {
    await page.clock.setFixedTime(new Date(2026, 0, 10, 15));
    await openPage(page, "Home");
    await expect(page.getByRole("heading", { name: "Good afternoon" })).toBeVisible();
    await expect(
      page.getByText(/^Speechify cannot read the keyboard on this system/),
    ).toContainText("speechify --toggle");
    await openPage(page, "Settings");
    await expect(
      page.getByText(/^Speechify cannot read the keyboard on this system/),
    ).toContainText("system shortcut");
  });
});

test.describe("After onboarding", () => {
  test.use({
    mockCommand: {
      reply(command) {
        if (command === "get_status") return { value: desktopStatus({ rewrite_reachable: true }) };
      },
    },
  });

  test("shows the shortcut hint in an empty library with all setup steps complete", async ({
    page,
  }) => {
    await page.getByRole("button", { name: "Clear history" }).click();
    await page.getByRole("button", { name: "Click again to delete everything" }).click();
    await expect(page.getByText("Nothing here yet")).toBeVisible();
    await page.clock.setFixedTime(new Date(2026, 0, 10, 20));
    await openPage(page, "Home");
    await expect(page.getByRole("heading", { name: "Good evening" })).toBeVisible();
    await expect(page.getByText("Hold your shortcut anywhere and start talking.")).toBeVisible();
    await expect(page.getByRole("heading", { name: "Getting started" })).toHaveCount(0);
    await expect(page.getByRole("heading", { name: "Ready when you are" })).toHaveCount(0);
    await openPage(page, "Models");
    await expect(page.getByText("Running on CPU", { exact: true })).toBeVisible();
  });
});
