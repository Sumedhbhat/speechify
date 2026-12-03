import type { Suggestion, Word } from "../shared/api";
import type { PageDependencies, Page } from "../shared/deps";
import { plural } from "../shared/format";
import {
  emptyState,
  errorText,
  createElement,
  iconButton,
  nextId,
  pageHeader,
  section,
  toast,
} from "../shared/ui";

const SOURCES: Record<string, string> = {
  manual: "Added by you",
  edit: "Learned from your edits",
  teacher: "Learned overnight",
};

function labelled(label: string, input: HTMLInputElement): HTMLElement {
  input.id = nextId("word");
  return createElement("div", { className: "stacked" }, [
    createElement("label", { htmlFor: input.id, textContent: label }),
    input,
  ]);
}

export function createDictionaryPage({ api }: PageDependencies): Page {
  let correcting = false;
  const heard = createElement("input", {
    type: "text",
    placeholder: "jason",
    autocomplete: "off",
    spellcheck: false,
  });
  const term = createElement("input", {
    type: "text",
    placeholder: "JSON",
    autocomplete: "off",
    spellcheck: false,
  });
  const heardField = labelled("Speechify hears", heard);
  const termField = labelled("Word or name", term);
  const error = createElement("p", { className: "field-error", role: "alert", hidden: true });
  const modeWord = createElement("button", {
    type: "button",
    textContent: "Add a word",
    onclick: () => setMode(false),
  });
  const modeFix = createElement("button", {
    type: "button",
    textContent: "Correct a misspelling",
    onclick: () => setMode(true),
  });
  const form = createElement(
    "form",
    { className: "add-form", onsubmit: (event: Event) => void submit(event) },
    [
      createElement("div", { className: "segmented", role: "group", "aria-label": "What to add" }, [
        modeWord,
        modeFix,
      ]),
      createElement("div", { className: "row fields" }, [
        heardField,
        termField,
        createElement("button", { type: "submit", className: "btn primary", textContent: "Add" }),
      ]),
      error,
    ],
  );
  const suggested = createElement("div");
  const list = createElement("div");

  function setMode(fix: boolean): void {
    correcting = fix;
    modeWord.setAttribute("aria-pressed", String(!fix));
    modeFix.setAttribute("aria-pressed", String(fix));
    heardField.hidden = !fix;
    term.previousElementSibling!.textContent = fix ? "Write it as" : "Word or name";
  }
  setMode(false);

  async function submit(event: Event): Promise<void> {
    event.preventDefault();
    const value = term.value.trim();
    if (!value) return;
    try {
      await api.addWord(correcting ? heard.value.trim() : "", value);
      heard.value = "";
      term.value = "";
      error.hidden = true;
      await refresh();
    } catch (failure) {
      error.textContent = errorText(failure);
      error.hidden = false;
    }
  }

  async function runDictionaryAction(action: () => Promise<void>): Promise<void> {
    try {
      await action();
      await refresh();
    } catch (failure) {
      toast(errorText(failure), "error");
    }
  }

  function suggestionRow(item: Suggestion): HTMLElement {
    return createElement("li", { className: "item" }, [
      createElement("div", { className: "item-main" }, [
        createElement("p", {}, [
          createElement("span", { className: "heard", textContent: item.heard }),
          " → ",
          createElement("strong", { textContent: item.term }),
        ]),
        createElement("p", {
          className: "hint",
          textContent: `You corrected this ${plural(item.count, "time")}`,
        }),
      ]),
      createElement("div", { className: "row" }, [
        createElement("button", {
          type: "button",
          className: "btn primary",
          textContent: "Accept",
          onclick: () => void runDictionaryAction(() => api.resolveSuggestion(item.id, true)),
        }),
        createElement("button", {
          type: "button",
          className: "btn",
          textContent: "Dismiss",
          onclick: () => void runDictionaryAction(() => api.resolveSuggestion(item.id, false)),
        }),
      ]),
    ]);
  }

  function wordRow(word: Word): HTMLElement {
    return createElement("li", { className: "item" }, [
      createElement("div", { className: "item-main" }, [
        word.heard
          ? createElement("p", {}, [
              createElement("span", { className: "heard", textContent: word.heard }),
              " → ",
              createElement("strong", { textContent: word.term }),
            ])
          : createElement("p", {}, [createElement("strong", { textContent: word.term })]),
        createElement("p", { className: "hint" }, [
          createElement("span", {
            className: `badge ${word.source}`,
            textContent: SOURCES[word.source] ?? word.source,
          }),
          word.hits > 0 && ` · used ${plural(word.hits, "time")}`,
        ]),
      ]),
      iconButton(
        "trash",
        `Delete ${word.term}`,
        () => void runDictionaryAction(() => api.removeWord(word.id)),
      ),
    ]);
  }

  async function refresh(): Promise<void> {
    const [words, suggestions] = await Promise.all([api.dictionary(), api.suggestions()]);
    suggested.replaceChildren(
      suggestions.length
        ? section(
            "Suggested",
            "Corrections you keep making. Accept one to apply it automatically.",
            [createElement("ul", { className: "items" }, suggestions.map(suggestionRow))],
          )
        : "",
    );
    list.replaceChildren(
      section(
        "Your words",
        "Deleting a learned word also stops Speechify from learning it again.",
        words.length
          ? [createElement("ul", { className: "items" }, words.map(wordRow))]
          : [
              emptyState(
                "No words yet",
                "Add names, places and jargon that Speechify should spell your way.",
              ),
            ],
      ),
    );
  }

  const element = createElement("div", { className: "page dictionary" }, [
    pageHeader("Dictionary", "Names, terms and spellings Speechify should get right."),
    form,
    suggested,
    list,
  ]);
  return { element, show: refresh };
}
