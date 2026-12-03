import type { PageDependencies, Page } from "./shared/deps";
import { createSettingsStore } from "./shared/settings";
import {
  emptyState,
  errorText,
  flashSaved,
  createElement,
  icon,
  toast,
  type IconName,
} from "./shared/ui";
import { createHomePage } from "./pages/home";
import { createInsightsPage } from "./pages/insights";
import { createDictionaryPage } from "./pages/dictionary";
import { createSnippetsPage } from "./pages/snippets";
import { createStylePage } from "./pages/style";
import { createNotesPage } from "./pages/notes";
import { createModelsPage } from "./pages/models";
import { createLearningPage } from "./pages/learning";
import { createSettingsPage } from "./pages/settings";

type PageId =
  | "home"
  | "insights"
  | "dictionary"
  | "snippets"
  | "style"
  | "notes"
  | "models"
  | "learning"
  | "settings";

const PAGES: { id: PageId; label: string; create: (dependencies: PageDependencies) => Page }[] = [
  { id: "home", label: "Home", create: createHomePage },
  { id: "insights", label: "Insights", create: createInsightsPage },
  { id: "dictionary", label: "Dictionary", create: createDictionaryPage },
  { id: "snippets", label: "Snippets", create: createSnippetsPage },
  { id: "style", label: "Style", create: createStylePage },
  { id: "notes", label: "Notes", create: createNotesPage },
  { id: "models", label: "Models", create: createModelsPage },
  { id: "learning", label: "Learning", create: createLearningPage },
  { id: "settings", label: "Settings", create: createSettingsPage },
];

const STATUS_MS = 15_000;

export function applyTheme(theme: string): void {
  if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme;
  else delete document.documentElement.dataset.theme;
}

export function createApp(root: HTMLElement, base: Pick<PageDependencies, "api" | "events">) {
  const settings = createSettingsStore(base.api, flashSaved, (message) => toast(message, "error"));
  const dependencies: PageDependencies = { ...base, settings, navigate };
  const pages = new Map<PageId, Page>();

  const statusDot = createElement("span", { className: "status-dot" });
  const statusText = createElement("span", { textContent: "Starting" });
  // Shown under the status so every screenshot says which build it came from.
  const versionLine = createElement("p", { className: "version-line" });
  const content = createElement("main", { className: "content", tabIndex: -1 });
  const links = PAGES.map(({ id, label }) =>
    createElement(
      "button",
      { type: "button", className: "nav-link", "data-page": id, onclick: () => navigate(id) },
      [icon(id as IconName), createElement("span", { textContent: label })],
    ),
  );

  root.replaceChildren(
    createElement("div", { className: "shell" }, [
      createElement("aside", { className: "sidebar" }, [
        createElement("div", { className: "brand" }, [
          createElement("span", { className: "brand-mark", "aria-hidden": "true" }),
          "Speechify",
        ]),
        createElement("nav", { "aria-label": "Pages" }, links),
        createElement("p", { className: "status-line", role: "status" }, [statusDot, statusText]),
        versionLine,
      ]),
      content,
    ]),
  );

  function navigate(target: string): void {
    const entry = PAGES.find((page) => page.id === target) ?? PAGES[0]!;
    let page = pages.get(entry.id);
    if (!page) {
      page = entry.create(dependencies);
      pages.set(entry.id, page);
    }
    for (const link of links) {
      if (link.dataset.page === entry.id) link.setAttribute("aria-current", "page");
      else link.removeAttribute("aria-current");
    }
    content.replaceChildren(page.element);
    content.scrollTop = 0;
    const shown = page;
    shown.show().catch((error: unknown) => {
      // Leave a way back in place of a half-drawn page, unless the user has moved on.
      if (content.firstChild !== shown.element) return;
      content.replaceChildren(
        emptyState("This page did not load", errorText(error), [
          createElement("button", {
            type: "button",
            className: "btn",
            textContent: "Try again",
            onclick: () => navigate(entry.id),
          }),
        ]),
      );
    });
  }

  async function refreshStatus(): Promise<void> {
    try {
      const asked = base.api.getStatus();
      // The version shows even when the model list fails, as that is when screenshots matter.
      void asked.then(
        (status) => (versionLine.textContent = `Version ${status.version}`),
        () => {},
      );
      const [status, models] = await Promise.all([asked, base.api.models()]);
      const model = models.find((m) => m.active);
      const device = status.speech_device.split(" ")[0];
      let state = "ready";
      let line = `Ready · ${model?.name}${device ? ` on ${device}` : ""}`;
      if (status.speech_error) [state, line] = ["error", status.speech_error];
      else if (!model) [state, line] = ["busy", "Choose a speech model"];
      else if (!status.speech_ready) [state, line] = ["busy", `Loading ${model.name}`];
      statusDot.dataset.state = state;
      statusText.textContent = line;
    } catch (error) {
      statusDot.dataset.state = "error";
      statusText.textContent = errorText(error);
    }
  }

  settings.subscribe((next) => applyTheme(next.theme));
  settings.load().then(
    (loaded) => applyTheme(loaded.theme),
    (error: unknown) => toast(errorText(error), "error"),
  );
  void base.events.navigate(navigate);
  void refreshStatus();
  setInterval(() => void refreshStatus(), STATUS_MS);
  navigate("home");
  return { navigate, refreshStatus };
}
