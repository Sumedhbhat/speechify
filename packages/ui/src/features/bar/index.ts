import type { Bar, BarAction } from "../../shared/api";
import type { Api, Events } from "../../shared/deps";
import { errorText, createElement, icon } from "../../shared/ui";

export interface BarDependencies {
  api: Pick<Api, "barAction" | "barHit" | "copyText">;
  events: Pick<Events, "bar" | "level" | "barHover">;
  frame: (callback: (time: number) => void) => number;
  cancelFrame: (id: number) => void;
  reducedMotion: () => boolean;
}

const WAVEFORM_BAR_COUNT = 9;
// Taller in the middle so the waveform reads as a voice, not a meter.
const WAVEFORM_BAR_HEIGHTS = [0.45, 0.6, 0.78, 0.92, 1, 0.92, 0.78, 0.6, 0.45];
const DONE_MS = 1200;
const COPIED_MS = 1000;
const NOTICE_MS = 4000;
const ERROR_MS = 6000;

export function createBar(
  root: HTMLElement,
  dependencies: BarDependencies,
): { show(bar: Bar): void } {
  const above = createElement("div", { className: "bar-above" });
  const pill = createElement("div", { className: "pill" });
  const announcement = createElement("div", { className: "sr-only", "aria-live": "polite" });
  root.append(createElement("div", { className: "bar-stack" }, [above, pill, announcement]));

  let timer: ReturnType<typeof setTimeout> | undefined;
  let frameId = 0;
  let level = 0;
  let smoothedLevel = 0;
  let generation = 0;
  let hovered = false;
  let reportedHitRegions = "";

  const reportHitRegions = () => {
    const roundedBounds = (rect: DOMRect) =>
      [rect.left, rect.top, rect.width, rect.height].map(Math.round);
    const extra = above.firstElementChild?.getBoundingClientRect();
    const rects = [roundedBounds(pill.getBoundingClientRect())];
    if (extra && extra.width > 0 && extra.height > 0) rects.push(roundedBounds(extra));
    const key = JSON.stringify(rects);
    if (key === reportedHitRegions) return;
    reportedHitRegions = key;
    void dependencies.api.barHit(rects).catch(() => {
      if (reportedHitRegions === key) reportedHitRegions = "";
    });
  };
  if (typeof ResizeObserver !== "undefined") {
    const observer = new ResizeObserver(reportHitRegions);
    observer.observe(pill);
    observer.observe(above);
  }
  root.addEventListener("animationend", reportHitRegions);
  root.addEventListener("transitionend", reportHitRegions);
  root.ownerDocument.defaultView?.addEventListener("resize", reportHitRegions);

  const sendBarAction = (action: BarAction) =>
    void dependencies.api.barAction(action).catch(() => undefined);
  // One pending timer at a time: a second Copy must not leave an older
  // dismissal running that would close whatever the bar shows next.
  const scheduleDismissal = (ms: number, then: () => void) => {
    clearTimeout(timer);
    timer = setTimeout(then, ms);
  };
  const idle = () => show({ state: "idle" });

  function createWaveform(): HTMLElement {
    const bars = Array.from({ length: WAVEFORM_BAR_COUNT }, () =>
      createElement("span", { className: "wave-bar" }),
    );
    const still = dependencies.reducedMotion();
    const tick = (time: number) => {
      // Fast attack, slow release, and a gentle drift so steady speech still moves.
      const rate = level > smoothedLevel ? 0.6 : 0.12;
      smoothedLevel += (level - smoothedLevel) * rate;
      level *= 0.92;
      const loud = Math.min(1, smoothedLevel * 1.8);
      bars.forEach((bar, i) => {
        const drift = still ? 1 : 0.72 + 0.28 * Math.sin(time / 150 + i * 1.7);
        const scale = 0.14 + 0.86 * loud * WAVEFORM_BAR_HEIGHTS[i]! * drift;
        bar.style.transform = `scaleY(${scale.toFixed(3)})`;
      });
      frameId = dependencies.frame(tick);
    };
    frameId = dependencies.frame(tick);
    return createElement("div", { className: "wave", "aria-hidden": "true" }, bars);
  }

  function pillButton(name: Parameters<typeof icon>[0], label: string, action: BarAction) {
    return createElement(
      "button",
      {
        type: "button",
        className: `pill-btn ${action}`,
        "aria-label": label,
        title: label,
        onclick: () => sendBarAction(action),
      },
      [icon(name)],
    );
  }

  function idlePill(): HTMLElement {
    return createElement(
      "button",
      {
        type: "button",
        className: "pill-idle",
        "aria-label": "Click to dictate",
        onclick: () => sendBarAction("click"),
      },
      [
        icon("mic"),
        createElement("span", { className: "pill-hint", textContent: "Click to dictate" }),
      ],
    );
  }

  function card(text: string, message: string): HTMLElement {
    const note = createElement("p", {
      className: "card-message",
      textContent: message,
      hidden: !message,
    });
    const copyGeneration = generation;
    const copy = createElement("button", {
      type: "button",
      className: "card-copy",
      textContent: "Copy",
      onclick: () =>
        dependencies.api.copyText(text).then(
          () => {
            if (copyGeneration !== generation) return;
            copy.textContent = "Copied";
            scheduleDismissal(COPIED_MS, () => {
              sendBarAction("dismiss");
              idle();
            });
          },
          (error: unknown) => {
            note.textContent = errorText(error);
            note.classList.add("error");
            note.hidden = false;
          },
        ),
    });
    return createElement(
      "div",
      { className: "card", role: "dialog", "aria-label": "Dictated text" },
      [
        createElement("div", { className: "card-text", tabIndex: 0, textContent: text }),
        createElement("div", { className: "card-actions" }, [
          copy,
          pillButton("close", "Dismiss", "dismiss"),
        ]),
        note,
      ],
    );
  }

  function notice(message: string, error: boolean, undo: boolean): HTMLElement {
    return createElement(
      "div",
      { className: `notice${error ? " error" : ""}`, role: error ? "alert" : "status" },
      [
        createElement("span", { textContent: message }),
        undo &&
          createElement("button", {
            type: "button",
            className: "notice-undo",
            textContent: "Undo",
            onclick: () => sendBarAction("undo"),
          }),
      ],
    );
  }

  function show(bar: Bar): void {
    generation += 1;
    clearTimeout(timer);
    dependencies.cancelFrame(frameId);
    above.replaceChildren();
    pill.className = `pill ${bar.state}`;
    pill.classList.toggle("hover", hovered);
    announcement.textContent = "";

    switch (bar.state) {
      case "idle":
        pill.replaceChildren(idlePill());
        break;
      case "listening":
        pill.classList.toggle("command", bar.command);
        pill.replaceChildren(
          pillButton("close", "Cancel dictation", "cancel"),
          bar.command
            ? createElement("span", { className: "pill-label", textContent: "Command" })
            : "",
          createWaveform(),
          bar.locked ? pillButton("stop", "Finish dictation", "click") : "",
        );
        announcement.textContent = bar.command ? "Listening for a command" : "Listening";
        break;
      case "processing":
        pill.replaceChildren(createElement("div", { className: "shimmer", "aria-hidden": "true" }));
        announcement.textContent = "Working on it";
        break;
      case "done": {
        const words = bar.words > 0 ? `${bar.words} ${bar.words === 1 ? "word" : "words"}` : "Done";
        pill.replaceChildren(
          icon("check"),
          createElement("span", { className: "pill-label", textContent: words }),
        );
        announcement.textContent = words;
        scheduleDismissal(DONE_MS, idle);
        break;
      }
      case "card":
        pill.className = "pill idle";
        pill.classList.toggle("hover", hovered);
        pill.replaceChildren(idlePill());
        above.replaceChildren(card(bar.text, bar.message));
        break;
      case "notice":
        pill.className = "pill idle";
        pill.classList.toggle("hover", hovered);
        pill.replaceChildren(idlePill());
        above.replaceChildren(notice(bar.message, bar.error, bar.undo));
        scheduleDismissal(bar.error ? ERROR_MS : NOTICE_MS, idle);
        break;
    }
    reportHitRegions();
  }

  void dependencies.events.bar(show);
  void dependencies.events.barHover((over) => {
    root.classList.add("tracked");
    hovered = over;
    pill.classList.toggle("hover", over);
  });
  void dependencies.events.level((value) => (level = Math.max(0, Math.min(1, value))));
  idle();
  return { show };
}
