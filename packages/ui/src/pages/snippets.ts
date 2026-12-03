import type { Snippet } from "../shared/api";
import type { PageDependencies, Page } from "../shared/deps";
import { plural } from "../shared/format";
import {
  emptyState,
  errorText,
  createElement,
  iconButton,
  pageHeader,
  section,
  toast,
} from "../shared/ui";

export function createSnippetsPage({ api }: PageDependencies): Page {
  let editing: number | null = null;
  const trigger = createElement("input", {
    id: "snippet-trigger",
    type: "text",
    placeholder: "my address",
    autocomplete: "off",
  });
  const expansion = createElement("textarea", {
    id: "snippet-expansion",
    rows: 4,
    placeholder: "42 Lake View Road\nBengaluru 560001",
  });
  const error = createElement("p", { className: "field-error", role: "alert", hidden: true });
  const heading = createElement("h2");
  const submitButton = createElement("button", { type: "submit", className: "btn primary" });
  const cancel = createElement("button", {
    type: "button",
    className: "btn",
    textContent: "Cancel",
    onclick: () => edit(null),
  });
  const form = createElement(
    "form",
    { className: "snippet-form", onsubmit: (event: Event) => void submit(event) },
    [
      heading,
      createElement("div", { className: "stacked" }, [
        createElement("label", { htmlFor: trigger.id, textContent: "When I say" }),
        trigger,
      ]),
      createElement("div", { className: "stacked" }, [
        createElement("label", { htmlFor: expansion.id, textContent: "Type this" }),
        expansion,
      ]),
      error,
      createElement("div", { className: "row" }, [submitButton, cancel]),
    ],
  );
  const list = createElement("div");

  function edit(snippet: Snippet | null): void {
    editing = snippet?.id ?? null;
    trigger.value = snippet?.trigger ?? "";
    expansion.value = snippet?.expansion ?? "";
    heading.textContent = snippet ? "Edit snippet" : "New snippet";
    submitButton.textContent = snippet ? "Save changes" : "Add snippet";
    cancel.hidden = !snippet;
    error.hidden = true;
    if (snippet) trigger.focus();
  }

  async function submit(event: Event): Promise<void> {
    event.preventDefault();
    try {
      await api.saveSnippet(editing, trigger.value.trim(), expansion.value);
      edit(null);
      await refresh();
    } catch (failure) {
      error.textContent = errorText(failure);
      error.hidden = false;
    }
  }

  async function remove(snippet: Snippet): Promise<void> {
    try {
      await api.deleteSnippet(snippet.id);
      if (editing === snippet.id) edit(null);
      await refresh();
    } catch (failure) {
      toast(errorText(failure), "error");
    }
  }

  function row(snippet: Snippet): HTMLElement {
    return createElement("li", { className: "item" }, [
      createElement("div", { className: "item-main" }, [
        createElement("p", {}, [createElement("strong", { textContent: `“${snippet.trigger}”` })]),
        createElement("p", { className: "expansion", textContent: snippet.expansion }),
        createElement("p", {
          className: "hint",
          textContent: snippet.hits ? `Used ${plural(snippet.hits, "time")}` : "Not used yet",
        }),
      ]),
      createElement("div", { className: "row" }, [
        iconButton("edit", `Edit ${snippet.trigger}`, () => edit(snippet)),
        iconButton("trash", `Delete ${snippet.trigger}`, () => void remove(snippet)),
      ]),
    ]);
  }

  async function refresh(): Promise<void> {
    const snippets = await api.snippets();
    list.replaceChildren(
      snippets.length
        ? createElement("ul", { className: "items" }, snippets.map(row))
        : emptyState(
            "No snippets yet",
            "Say “my address” and Speechify types the whole thing. Add your first one here.",
          ),
    );
  }

  edit(null);
  const element = createElement("div", { className: "page snippets" }, [
    pageHeader("Snippets", "Short phrases that expand into text you type often."),
    createElement("div", { className: "columns wide-left" }, [
      section("Your snippets", "", [list]),
      form,
    ]),
  ]);
  return { element, show: refresh };
}
