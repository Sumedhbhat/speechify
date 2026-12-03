import type { Insights } from "../shared/api";
import { calendar, histogram, shareList } from "../shared/charts";
import type { PageDependencies, Page } from "../shared/deps";
import {
  categoryLabel,
  formatNumber,
  formatSeconds,
  hourLabel,
  percent,
  plural,
} from "../shared/format";
import { emptyState, createElement, pageHeader, section } from "../shared/ui";

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

function totals(data: Insights): HTMLElement {
  const item = (label: string, value: number, unit = "") =>
    createElement("div", { className: "stat" }, [
      createElement("dt", { textContent: label }),
      createElement("dd", {}, [
        formatNumber(value),
        unit && createElement("span", { className: "unit", textContent: unit }),
      ]),
    ]);
  return createElement("dl", { className: "stats wide" }, [
    item("Words", data.words),
    item("Dictations", data.dictations),
    item("Spoken", data.minutes_spoken, "min"),
    item("Speed", data.wpm, "wpm"),
    item("Time saved", data.minutes_saved, "min"),
    item("Auto-fixes", data.fixes),
  ]);
}

function agreement(data: Insights, navigate: (page: string) => void): HTMLElement {
  if (data.teacher_agreement === null) {
    return emptyState(
      "Nothing reviewed yet",
      "Turn on the nightly teacher and it will re-check your dictations with a bigger model, then show how often the everyday model heard the same words.",
      [
        createElement("button", {
          type: "button",
          className: "btn",
          textContent: "Open Learning",
          onclick: () => navigate("learning"),
        }),
      ],
    );
  }
  return createElement("p", { className: "big-figure" }, [
    createElement("span", { className: "figure", textContent: percent(data.teacher_agreement) }),
    createElement("span", {
      className: "hint",
      textContent: `of words the same as the nightly teacher heard, from ${plural(data.reviewed, "reviewed dictation")}. The teacher can be wrong too, so this is not a true accuracy score.`,
    }),
  ]);
}

function render(data: Insights, navigate: (page: string) => void): HTMLElement[] {
  if (data.dictations === 0) {
    return [
      emptyState(
        "Nothing to show yet",
        "Your insights fill in as you dictate: how much you have said, where you say it, and how quickly it is typed.",
      ),
    ];
  }
  const hours = Array.from({ length: 24 }, (_, hour) => hourLabel(hour));
  return [
    totals(data),
    section("Activity", "Words dictated each day.", [
      calendar(data.days),
      createElement("p", { className: "streaks" }, [
        createElement("span", {}, [
          createElement("strong", { textContent: plural(data.streak, "day") }),
          " current streak",
        ]),
        createElement("span", {}, [
          createElement("strong", { textContent: plural(data.longest_streak, "day") }),
          " longest streak",
        ]),
        createElement("span", {}, [
          createElement("strong", { textContent: plural(data.active_days, "day") }),
          " active",
        ]),
      ]),
    ]),
    createElement("div", { className: "columns" }, [
      section("Apps", "Where your words go.", [shareList(data.apps)]),
      section("Kinds of writing", "How each app was treated.", [
        shareList(data.categories, categoryLabel),
      ]),
    ]),
    createElement("div", { className: "columns" }, [
      section("Time of day", "Words by hour.", [histogram(data.hours, hours, 6, "word")]),
      section("Day of week", "Words by weekday.", [histogram(data.weekdays, WEEKDAYS, 1, "word")]),
    ]),
    createElement("div", { className: "columns" }, [
      section("Speed", "From letting go of the shortcut to text appearing.", [
        createElement("dl", { className: "stats" }, [
          createElement("div", { className: "stat" }, [
            createElement("dt", { textContent: "Typical" }),
            createElement("dd", { textContent: formatSeconds(data.median_ms) }),
          ]),
          createElement("div", { className: "stat" }, [
            createElement("dt", { textContent: "Slowest 5%" }),
            createElement("dd", { textContent: formatSeconds(data.p95_ms) }),
          ]),
          createElement("div", { className: "stat" }, [
            createElement("dt", { textContent: "Tidied by language model" }),
            createElement("dd", { textContent: percent(data.rewritten_share) }),
          ]),
        ]),
      ]),
      section("Agreement with the teacher", "Measured by the nightly review.", [
        agreement(data, navigate),
      ]),
    ]),
  ];
}

export function createInsightsPage({ api, navigate }: PageDependencies): Page {
  const body = createElement("div");
  const element = createElement("div", { className: "page insights" }, [
    pageHeader("Insights", "A quiet record of how you use your voice."),
    body,
  ]);
  return {
    element,
    async show() {
      body.replaceChildren(...render(await api.getInsights(), navigate));
    },
  };
}
