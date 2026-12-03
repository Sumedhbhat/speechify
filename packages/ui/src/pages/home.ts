import type { Insights, Settings, Status } from "../shared/api";
import type { PageDependencies, Page } from "../shared/deps";
import { formatNumber, greeting, plural } from "../shared/format";
import { createElement, icon, type Child } from "../shared/ui";
import { createHistory } from "../features/history";

function stat(label: string, value: string, unit = ""): HTMLElement {
  return createElement("div", { className: "stat" }, [
    createElement("dt", { textContent: label }),
    createElement("dd", {}, [
      value,
      unit && createElement("span", { className: "unit", textContent: unit }),
    ]),
  ]);
}

function stats(insights: Insights): HTMLElement {
  return createElement("dl", { className: "stats" }, [
    stat("Words this week", formatNumber(insights.week_words)),
    stat("Speaking speed", formatNumber(insights.wpm), "wpm"),
    stat("Streak", formatNumber(insights.streak), insights.streak === 1 ? "day" : "days"),
    stat("Time saved", formatNumber(insights.minutes_saved), "min"),
  ]);
}

function step(done: boolean, title: string, body: Child[], action?: HTMLElement): HTMLElement {
  return createElement("li", { className: `step${done ? " done" : ""}` }, [
    createElement("span", { className: "step-mark", "aria-hidden": "true" }, [
      done ? icon("check") : "",
    ]),
    createElement("div", { className: "step-body" }, [
      createElement("p", { className: "step-title" }, [
        title,
        createElement("span", { className: "sr-only", textContent: done ? " (done)" : "" }),
      ]),
      createElement("p", { className: "hint" }, body),
    ]),
    action,
  ]);
}

function checklist(
  status: Status,
  settings: Settings,
  navigate: (page: string) => void,
): HTMLElement | null {
  const navigationButton = (page: string, label: string) =>
    createElement("button", {
      type: "button",
      className: "btn",
      textContent: label,
      onclick: () => navigate(page),
    });
  const key = createElement("kbd", { textContent: settings.hotkeys.push_to_talk });
  const shortcut = status.shortcuts
    ? step(true, "Hold your shortcut and speak", [
        "Hold ",
        key,
        " in any app, speak, and let go. The text is typed where your cursor is.",
      ])
    : status.wayland
      ? step(false, "Start dictating from the bar", [
          "Global shortcuts are not available on Wayland. Click the small bar at the bottom of the screen, or bind ",
          createElement("code", { textContent: "speechify --toggle" }),
          " to a shortcut in your system settings.",
        ])
      : status.platform === "macos"
        ? step(false, "Let Speechify see your shortcut", [
            "Enable Speechify under System Settings › Privacy & Security › Accessibility. Access is checked every second. If already enabled after an update, remove and re-add the current app, then reopen this page. Until then, click the small bar at the bottom of the screen to dictate.",
          ])
        : step(false, "Start dictating from the bar", [
            "Speechify cannot read the keyboard on this system. Click the small bar at the bottom of the screen, or bind ",
            createElement("code", { textContent: "speechify --toggle" }),
            " to a shortcut in your system settings.",
          ]);
  const items = [
    status.speech_ready
      ? step(true, "Speech model ready", ["Everything you say is recognised on this computer."])
      : step(
          false,
          "Get a speech model",
          ["Download one to start dictating. It stays on this computer."],
          navigationButton("models", "Choose a model"),
        ),
    status.rewrite_reachable
      ? step(true, "Language model connected", [
          "Longer dictations are tidied by the model before they are typed.",
        ])
      : step(
          false,
          "Connect a language model (optional)",
          [
            "A local model, through Ollama or any OpenAI-compatible server, tidies longer dictations more naturally than rules alone.",
          ],
          navigationButton("models", "Set up"),
        ),
    shortcut,
  ];
  if (items.every((item) => item.classList.contains("done"))) return null;
  const ready = status.speech_ready && status.rewrite_reachable;
  return createElement("section", { className: "section checklist" }, [
    createElement("h2", { textContent: ready ? "Ready when you are" : "Getting started" }),
    createElement("ol", { className: "steps" }, items),
  ]);
}

export function createHomePage(dependencies: PageDependencies): Page {
  const { api, settings } = dependencies;
  const top = createElement("div");
  const history = createHistory(dependencies);
  const element = createElement("div", { className: "page home" }, [top, history.element]);

  return {
    element,
    async show() {
      const [insights, status, current] = await Promise.all([
        api.getInsights(),
        api.getStatus(),
        settings.load(),
      ]);
      top.replaceChildren(
        createElement("header", { className: "page-header" }, [
          createElement("h1", { textContent: greeting(new Date().getHours()) }),
          createElement("p", {
            className: "lede",
            textContent:
              insights.today_words > 0
                ? `You have dictated ${plural(insights.today_words, "word")} today.`
                : !status.speech_ready
                  ? "Download a speech model below, then start talking."
                  : status.shortcuts
                    ? "Hold your shortcut anywhere and start talking."
                    : "Click the small bar at the bottom of the screen and start talking.",
          }),
        ]),
        stats(insights),
      );
      const steps = checklist(status, current, dependencies.navigate);
      if (steps) top.append(steps);
      await history.refresh();
    },
  };
}
