import type { Dictation } from "../../shared/api";
import type { PageDependencies } from "../../shared/deps";
import {
  categoryLabel,
  dayKey,
  dayLabel,
  OUTCOME_LABELS,
  timeOfDay,
  todayKey,
} from "../../shared/format";
import { modelLine, formatSeconds, stepsLine, waitBreakdown, waitLine } from "./timing";
import {
  confirmButton,
  debounce,
  emptyState,
  errorText,
  createElement,
  iconButton,
  toast,
} from "../../shared/ui";

const PAGE = 50;

function displayedText(item: Dictation): string {
  return item.edited ?? item.text;
}

type Cleanup = { chip: string; className: string; detail: string };

function cleanupSummary(item: Dictation): Cleanup {
  if (item.rewritten) {
    return {
      chip: "Language model",
      className: "chip accent",
      detail: `${item.command ? "Written" : "Tidied"} by the language model (${item.rewrite_model})`,
    };
  }
  if (item.rewrite_ms > 0) {
    return {
      chip: "Language model answer not used",
      className: "chip warn",
      detail: "The language model was asked, but its answer was not used",
    };
  }
  return {
    chip: "Not tidied by language model",
    className: "chip",
    detail: "Not tidied by the language model",
  };
}

export function createHistory({ api, events }: PageDependencies) {
  let items: Dictation[] = [];
  let query = "";
  let request = 0;
  let editing: number | null = null;
  let draft = "";
  // Each edit gets a number, so a save that finishes after its edit was
  // cancelled or replaced does not close the edit that is open now.
  let session = 0;
  const flagging = new Set<number>();
  let stale = false;
  let audio: HTMLAudioElement | null = null;
  const expanded = new Set<number>();
  const rows = new Map<number, HTMLElement>();

  const list = createElement("div", { className: "history-list" });
  const more = createElement("button", {
    type: "button",
    className: "btn more",
    textContent: "Load more",
    hidden: true,
    onclick: () => void loadHistoryWithError(false),
  });
  const searchInput = createElement("input", {
    type: "search",
    className: "search",
    placeholder: "Search what you said",
    "aria-label": "Search history",
    oninput: () => search(searchInput.value.trim()),
  });
  const search = debounce((value: string) => {
    query = value;
    void loadHistoryWithError(true);
  }, 250);
  const clear = confirmButton("Clear history", "Click again to delete everything", () =>
    api.deleteDictations(null).then(
      () => loadHistoryWithError(true),
      (error: unknown) => toast(errorText(error), "error"),
    ),
  );

  const element = createElement(
    "section",
    { className: "section history", "aria-labelledby": "history-title" },
    [
      createElement("div", { className: "section-head" }, [
        createElement("h2", { id: "history-title", textContent: "History" }),
        createElement("div", { className: "section-tools" }, [searchInput, clear]),
      ]),
      list,
      more,
    ],
  );

  async function load(reset: boolean): Promise<void> {
    const token = ++request;
    const offset = reset ? 0 : items.length;
    const page = await api.history(query, PAGE, offset);
    if (token !== request) return;
    items = reset ? page : [...items, ...page];
    more.hidden = page.length < PAGE;
    if (editing !== null && !items.some((item) => item.id === editing)) {
      editing = null;
      session += 1;
    }
    render();
  }

  function loadHistoryWithError(reset: boolean): Promise<void> {
    return load(reset).catch((error: unknown) => toast(errorText(error), "error"));
  }

  function render(): void {
    rows.clear();
    if (items.length === 0) {
      list.replaceChildren(
        query
          ? emptyState("Nothing matches", `No dictation contains “${query}”.`)
          : emptyState(
              "Nothing here yet",
              "Everything you dictate shows up here, so you can copy it again, play it back or correct it.",
            ),
      );
      return;
    }
    const today = todayKey();
    const groups: HTMLElement[] = [];
    let current = "";
    let historyList = createElement("ul", { className: "entries" });
    for (const item of items) {
      const key = dayKey(item.created_at, item.offset_min);
      if (key !== current) {
        current = key;
        historyList = createElement("ul", { className: "entries" });
        groups.push(
          createElement("div", { className: "day" }, [
            createElement("h3", { textContent: dayLabel(key, today) }),
            historyList,
          ]),
        );
      }
      const historyRow = row(item);
      rows.set(item.id, historyRow);
      historyList.append(historyRow);
    }
    list.replaceChildren(...groups);
  }

  function redrawRow(item: Dictation): void {
    const old = rows.get(item.id)!;
    const focused = document.activeElement as HTMLElement;
    const action = old.contains(focused) ? focused.dataset.action : undefined;
    const historyRow = row(item);
    old.replaceWith(historyRow);
    rows.set(item.id, historyRow);
    if (action) historyRow.querySelector<HTMLElement>(`[data-action="${action}"]`)!.focus();
  }

  function row(item: Dictation): HTMLElement {
    const open = expanded.has(item.id);
    const tidied = cleanupSummary(item);
    const actions = createElement("div", { className: "entry-actions" }, [
      iconButton("copy", "Copy", () => void copy(item), { "data-action": "copy" }),
      item.audio &&
        iconButton("play", "Play recording", () => void play(item), { "data-action": "play" }),
      iconButton("flag", item.flagged ? "Unflag" : "Flag for review", () => void flag(item), {
        "data-action": "flag",
        "aria-pressed": String(item.flagged),
      }),
      iconButton("edit", "Edit", () => startEdit(item), { "data-action": "edit" }),
      iconButton("trash", "Delete", () => void remove(item), { "data-action": "delete" }),
      iconButton("chevron", open ? "Hide details" : "Show details", () => toggleDetails(item), {
        "data-action": "details",
        "aria-expanded": String(open),
        className: "icon-btn chevron",
      }),
    ]);
    return createElement(
      "li",
      { className: `entry${item.flagged ? " flagged" : ""}${open ? " open" : ""}` },
      [
        createElement("div", { className: "entry-meta" }, [
          createElement("time", { textContent: timeOfDay(item.created_at, item.offset_min) }),
          createElement("span", { className: "entry-app", textContent: item.app || "Unknown app" }),
          createElement("span", { className: "chip", textContent: categoryLabel(item.category) }),
          createElement("span", {
            className: tidied.className,
            textContent: tidied.chip,
            title: tidied.detail,
          }),
          createElement("span", {
            className: "entry-wait",
            textContent: formatSeconds(waitBreakdown(item).total),
            title: "How long you waited after you stopped",
          }),
          item.command &&
            createElement("span", { className: "chip accent", textContent: "Command" }),
          item.flagged && createElement("span", { className: "chip warn", textContent: "Flagged" }),
        ]),
        editing === item.id
          ? editor(item)
          : createElement("p", { className: "entry-text", textContent: displayedText(item) }),
        actions,
        open && detail(item, tidied),
      ],
    );
  }

  function detail(item: Dictation, tidied: Cleanup): HTMLElement {
    const steps = stepsLine(item);
    const model = modelLine(item);
    const pair = (label: string, value: string) => [
      createElement("dt", { textContent: label }),
      createElement("dd", { textContent: value }),
    ];
    return createElement("dl", { className: "detail" }, [
      ...pair("Heard", item.raw),
      ...pair("Typed", item.text),
      ...(item.edited === null ? [] : pair("Corrected", item.edited)),
      ...(item.teacher_text === null ? [] : pair("Teacher's version", item.teacher_text)),
      ...pair("Clean-up", tidied.detail),
      ...pair("Wait", `${waitLine(item)}  (speech + clean-up + other)`),
      ...(steps === null ? [] : pair("Steps", steps)),
      ...(model === null ? [] : pair("Language model", model)),
      ...pair("Speech model", item.speech_model),
      ...pair("Result", OUTCOME_LABELS[item.outcome]),
    ]);
  }

  function editor(item: Dictation): HTMLElement {
    const area = createElement("textarea", {
      className: "entry-edit",
      value: draft,
      rows: 3,
      "aria-label": "Corrected text",
      oninput: () => (draft = area.value),
    });
    const save = async () => {
      const text = area.value.trim();
      const savingSession = session;
      try {
        const learned = await api.editDictation(item.id, text);
        if (learned.length)
          toast(`Learned: ${learned.map((r) => `${r.from} → ${r.to}`).join(", ")}`);
        else toast("Correction saved");
        item.edited = text;
        if (savingSession === session) stopEdit(item);
        else if (rows.has(item.id) && editing !== item.id) redrawRow(item);
      } catch (error) {
        toast(errorText(error), "error");
      }
    };
    queueMicrotask(() => area.focus());
    return createElement("div", { className: "entry-editor" }, [
      area,
      createElement("div", { className: "row" }, [
        createElement("button", {
          type: "button",
          className: "btn primary",
          textContent: "Save",
          "data-action": "edit",
          onclick: () => void save(),
        }),
        createElement("button", {
          type: "button",
          className: "btn",
          textContent: "Cancel",
          "data-action": "edit",
          onclick: () => stopEdit(item),
        }),
      ]),
    ]);
  }

  function startEdit(item: Dictation): void {
    const previous = items.find((other) => other.id === editing);
    editing = item.id;
    draft = displayedText(item);
    session += 1;
    if (previous && previous !== item) redrawRow(previous);
    redrawRow(item);
  }

  function stopEdit(item: Dictation): void {
    editing = null;
    session += 1;
    if (rows.has(item.id)) redrawRow(item);
    if (stale) {
      stale = false;
      void loadHistoryWithError(true);
    }
  }

  function toggleDetails(item: Dictation): void {
    if (!expanded.delete(item.id)) expanded.add(item.id);
    redrawRow(item);
  }

  async function copy(item: Dictation): Promise<void> {
    try {
      await api.copyText(displayedText(item));
      toast("Copied");
    } catch (error) {
      toast(errorText(error), "error");
    }
  }

  async function play(item: Dictation): Promise<void> {
    try {
      const url = await api.dictationAudio(item.id);
      if (!url) {
        toast("This recording is no longer available.");
        return;
      }
      audio?.pause();
      audio = new Audio(url);
      await audio.play();
    } catch (error) {
      toast(errorText(error), "error");
    }
  }

  async function flag(item: Dictation): Promise<void> {
    if (flagging.has(item.id)) return;
    flagging.add(item.id);
    const wanted = !item.flagged;
    try {
      await api.flagDictation(item.id, wanted);
      item.flagged = wanted;
      if (rows.has(item.id)) redrawRow(item);
    } catch (error) {
      toast(errorText(error), "error");
    } finally {
      flagging.delete(item.id);
    }
  }

  async function remove(item: Dictation): Promise<void> {
    try {
      await api.deleteDictations([item.id]);
      items = items.filter((other) => other.id !== item.id);
      render();
      if (editing === item.id) stopEdit(item);
    } catch (error) {
      toast(errorText(error), "error");
    }
  }

  function refresh(): Promise<void> {
    if (editing !== null) {
      stale = true;
      return Promise.resolve();
    }
    return load(true);
  }

  void events.historyChanged(
    () => void refresh().catch((error: unknown) => toast(errorText(error), "error")),
  );
  return { element, refresh };
}
