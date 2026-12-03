import type { Progress, RewriteStatus, Settings, SpeechModel, Status } from "../shared/api";
import { number, select, text, toggle } from "../shared/controls";
import type { PageDependencies, Page } from "../shared/deps";
import { formatBytes } from "../shared/format";
import {
  confirmButton,
  errorText,
  createElement,
  icon,
  pageHeader,
  section,
  toast,
} from "../shared/ui";

export const HEARTBEAT_MS = 10_000;

const OLLAMA_URL = "http://127.0.0.1:11434";

const DEVICES: [string, string][] = [
  ["auto", "Automatic"],
  ["cpu", "Processor (CPU)"],
  ["vulkan", "Graphics card (Vulkan)"],
  ["metal", "Apple GPU (Metal)"],
  ["cuda", "NVIDIA GPU (CUDA)"],
];

function meter(progress: Progress): { element: HTMLElement; update: (progress: Progress) => void } {
  const bar = createElement("progress", { max: 1 });
  const label = createElement("span", { className: "hint" });
  const update = (next: Progress) => {
    if (next.total > 0) {
      bar.max = next.total;
      bar.value = next.done;
      label.textContent = `${formatBytes(next.done)} of ${formatBytes(next.total)}`;
    } else {
      bar.removeAttribute("value");
      label.textContent = "Starting";
    }
  };
  update(progress);
  return { element: createElement("div", { className: "meter" }, [bar, label]), update };
}

/**
 * Whether Ollama already has `name`. Ollama lists a bare name as "name:latest"
 * and ignores case. Only a colon after the last "/" is a tag; one before it is
 * a registry port, as in "host:5000/team/model".
 */
export function ollamaHas(models: string[], name: string): boolean {
  if (!name.trim()) return false;
  const wanted = ollamaName(name);
  return models.some((listed) => ollamaName(listed) === wanted);
}

function ollamaName(name: string): string {
  const lower = name.trim().toLowerCase();
  const tagged = lower.slice(lower.lastIndexOf("/") + 1).includes(":");
  return tagged ? lower : `${lower}:latest`;
}

export function createModelsPage(dependencies: PageDependencies): Page {
  const { api, events, settings: store } = dependencies;
  const downloads = new Map<string, Progress>();
  const meters = new Map<string, (progress: Progress) => void>();
  let models: SpeechModel[] = [];
  let pull: Progress | null = null;
  let reach: RewriteStatus = { reachable: false, models: [] };
  let server = "";
  let modelInput: HTMLInputElement | undefined;

  const cards = createElement("div", { className: "model-grid" });
  const device = createElement("div");
  const language = createElement("div");
  const pullMeter = createElement("div", { className: "pull" });
  const reachNote = createElement("p");
  const modelList = createElement("datalist", { id: "rewrite-models" });
  const refreshButton = createElement(
    "button",
    {
      type: "button",
      className: "btn",
      title: "Check the server now (it is also checked every 10 seconds)",
      onclick: () => void refreshRewriteServer(),
    },
    [icon("refresh"), "Refresh"],
  );
  const reachRow = createElement("div", { className: "reach" }, [reachNote, refreshButton]);
  let shown = "";
  // Page loads and server checks share this ID so a stale reply from either path cannot replace newer status.
  let latestStatusRequestId = 0;
  let heartbeat: ReturnType<typeof setTimeout> | undefined;
  const pullButton = createElement(
    "button",
    {
      type: "button",
      className: "btn",
      onclick: () =>
        void runModelAction(async () => {
          // A model name typed just before clicking may still be saving.
          const current = await store.settled();
          pull = { id: current.rewrite.model, done: 0, total: 0, finished: false, error: "" };
          renderPull();
          await api.pullRewriteModel(current.rewrite.model);
        }),
    },
    [icon("download"), "Download with Ollama"],
  );
  const pulled = createElement("p", { className: "status-note ok", hidden: true });

  async function runModelAction(run: () => Promise<unknown>): Promise<void> {
    try {
      await run();
    } catch (error) {
      toast(errorText(error), "error");
    }
  }

  async function reloadModels(): Promise<void> {
    models = await api.models();
    renderCards();
  }

  function card(model: SpeechModel): HTMLElement {
    const progress = downloads.get(model.id);
    const tags = createElement("p", { className: "tags" }, [
      createElement("span", { className: "chip", textContent: formatBytes(model.bytes) }),
      model.wants_gpu &&
        createElement("span", { className: "chip", textContent: "Needs a graphics card" }),
      model.active &&
        createElement("span", { className: "chip accent", textContent: "Used for dictation" }),
      model.teacher && createElement("span", { className: "chip", textContent: "Nightly review" }),
    ]);
    let actions: HTMLElement;
    if (progress) {
      const progressMeter = meter(progress);
      meters.set(model.id, progressMeter.update);
      actions = createElement("div", { className: "model-actions" }, [
        progressMeter.element,
        createElement("button", {
          type: "button",
          className: "btn",
          textContent: "Cancel",
          onclick: () => void runModelAction(() => api.cancelDownload(model.id)),
        }),
      ]);
    } else if (!model.installed) {
      actions = createElement("div", { className: "model-actions" }, [
        createElement(
          "button",
          { type: "button", className: "btn primary", onclick: () => void download(model) },
          [icon("download"), "Download"],
        ),
      ]);
    } else {
      actions = createElement("div", { className: "model-actions" }, [
        confirmButton(
          "Delete",
          "Delete it?",
          () => void runModelAction(() => api.deleteModel(model.id).then(reloadModels)),
        ),
      ]);
    }
    return createElement("article", { className: `model${model.active ? " active" : ""}` }, [
      createElement("h3", { textContent: model.name }),
      tags,
      createElement("p", { className: "model-notes", textContent: model.notes }),
      actions,
    ]);
  }

  function renderCards(): void {
    meters.clear();
    cards.replaceChildren(...models.map(card));
  }

  async function download(model: SpeechModel): Promise<void> {
    downloads.set(model.id, {
      id: model.id,
      done: 0,
      total: model.bytes,
      finished: false,
      error: "",
    });
    renderCards();
    try {
      await api.downloadModel(model.id);
    } catch (error) {
      downloads.delete(model.id);
      renderCards();
      toast(errorText(error), "error");
    }
  }

  function renderDevice(settings: Settings, status: Status): void {
    device.replaceChildren(
      select(store, settings, {
        label: "Run speech on",
        hint: "Automatic picks your graphics card when it can and falls back to the processor.",
        options: DEVICES,
        get: (s) => s.speech.device,
        set: (s, v) => (s.speech.device = v),
      }),
      status.speech_error
        ? createElement("p", { className: "status-note error", textContent: status.speech_error })
        : createElement("p", {
            className: "status-note",
            textContent: status.speech_device
              ? `Running on ${status.speech_device}`
              : "The model loads when you first dictate.",
          }),
    );
  }

  function renderPullButton(): void {
    const wanted = modelInput?.value.trim() ?? "";
    const have = reach.reachable && ollamaHas(reach.models, wanted);
    pullButton.hidden = have;
    pulled.hidden = !have;
    pulled.textContent = have ? `${wanted} is downloaded` : "";
  }

  function renderPull(): void {
    if (!pull) {
      pullMeter.replaceChildren();
      return;
    }
    pullMeter.replaceChildren(meter(pull).element);
  }

  function renderRewriteServerStatus(answer: RewriteStatus): void {
    reach = answer;
    renderPullButton();
    const key = JSON.stringify(answer);
    if (key === shown) return;
    shown = key;
    const ok = answer.reachable;
    reachNote.className = `status-note${ok ? " ok" : " error"}`;
    reachNote.replaceChildren(
      createElement("span", { className: "status-dot", "data-state": ok ? "ready" : "error" }),
      ok ? "Connected" : "Can't reach the server. If you use Ollama, check that it is running.",
    );
    modelList.replaceChildren(
      ...answer.models.map((name) => createElement("option", { value: name })),
    );
    pullButton.disabled = !ok;
  }

  async function checkRewriteServer(): Promise<void> {
    const requestId = ++latestStatusRequestId;
    const answer = await api.rewriteStatus();
    if (requestId === latestStatusRequestId) renderRewriteServerStatus(answer);
  }

  async function refreshRewriteServer(): Promise<void> {
    const focused = document.activeElement === refreshButton;
    refreshButton.disabled = true;
    await runModelAction(async () => {
      // A server address typed just before clicking may still be saving.
      await store.settled();
      await checkRewriteServer();
    });
    refreshButton.disabled = false;
    // Disabling drops keyboard focus; give it back unless the user moved on.
    if (focused && document.activeElement === document.body) refreshButton.focus();
  }

  function startHeartbeat(): void {
    clearTimeout(heartbeat);
    heartbeat = setTimeout(() => void pollRewriteServer(), HEARTBEAT_MS);
  }

  async function pollRewriteServer(): Promise<void> {
    if (!element.isConnected) return;
    if (!document.hidden) await checkRewriteServer().catch(() => undefined);
    // The next beat is timed from the end of this one, so a slow server is never asked twice at once.
    startHeartbeat();
  }

  function renderLanguage(settings: Settings, status: Status, current: boolean): void {
    const modelField = text(store, settings, {
      label: "Model",
      placeholder: "qwen3:1.7b",
      list: modelList.id,
      get: (s) => s.rewrite.model,
      set: (s, v) => (s.rewrite.model = v),
    });
    modelInput = modelField.querySelector("input")!;
    modelInput.addEventListener("input", renderPullButton);
    server = settings.rewrite.url;
    if (current)
      renderRewriteServerStatus({
        reachable: status.rewrite_reachable,
        models: status.rewrite_models,
      });
    language.replaceChildren(
      toggle(store, settings, {
        label: "Tidy text with a language model",
        hint: "A local model tidies longer dictations. Without it, or if it is slow or unreachable, the built-in rules are used.",
        get: (s) => s.rewrite.enabled,
        set: (s, v) => (s.rewrite.enabled = v),
      }),
      text(store, settings, {
        label: "Server",
        hint: "Use local Ollama or enter an OpenAI-compatible address ending in /v1.",
        placeholder: OLLAMA_URL,
        type: "url",
        get: (s) => s.rewrite.url,
        set: (s, v) => (s.rewrite.url = v),
        reset: { label: "Use Ollama default", value: OLLAMA_URL },
      }),
      reachRow,
      modelField,
      modelList,
      createElement("div", { className: "row" }, [pullButton, pulled]),
      pullMeter,
      number(store, settings, {
        label: "Give up after",
        hint: "If the model is slower than this, the text from the built-in rules is typed instead.",
        min: 500,
        max: 60000,
        step: 500,
        unit: "ms",
        get: (s) => s.rewrite.timeout_ms,
        set: (s, v) => (s.rewrite.timeout_ms = v),
      }),
      number(store, settings, {
        label: "Skip short dictations",
        hint: "Dictations with fewer words than this skip the model and use only the built-in rules.",
        min: 0,
        max: 100,
        unit: "words",
        get: (s) => s.rewrite.min_words,
        set: (s, v) => (s.rewrite.min_words = v),
      }),
      toggle(store, settings, {
        label: "Use a custom cleanup prompt",
        hint: "Switch off to use the built-in prompt and keep your custom text saved.",
        get: (s) => s.rewrite.use_custom_prompt,
        set: (s, v) => (s.rewrite.use_custom_prompt = v),
      }),
      text(store, settings, {
        label: "Custom cleanup prompt",
        hint: "Replaces the built-in model instructions for style, spelling, numbers, vocabulary, and learned examples. An empty field uses the built-in prompt.",
        rows: 5,
        get: (s) => s.rewrite.custom_prompt,
        set: (s, v) => (s.rewrite.custom_prompt = v),
      }),
      createElement("details", { className: "advanced" }, [
        createElement("summary", { textContent: "Remote speech server" }),
        createElement("p", {
          className: "hint",
          textContent:
            "Send audio to an OpenAI-compatible transcription server instead of recognising it here. Leave empty to stay local.",
        }),
        text(store, settings, {
          label: "Address",
          placeholder: "http://192.168.1.20:8080/v1",
          type: "url",
          get: (s) => s.speech.remote_url,
          set: (s, v) => (s.speech.remote_url = v),
        }),
        text(store, settings, {
          label: "Key",
          type: "password",
          get: (s) => s.speech.remote_key,
          set: (s, v) => (s.speech.remote_key = v),
        }),
        text(store, settings, {
          label: "Model name",
          get: (s) => s.speech.remote_model,
          set: (s, v) => (s.speech.remote_model = v),
        }),
      ]),
    );
    renderPullButton();
    renderPull();
  }

  void events.modelProgress((progress) => {
    if (progress.finished) {
      downloads.delete(progress.id);
      if (progress.error) toast(progress.error, "error");
      void runModelAction(reloadModels);
      return;
    }
    const known = downloads.has(progress.id);
    downloads.set(progress.id, progress);
    if (known) meters.get(progress.id)?.(progress);
    else renderCards();
  });

  void events.rewriteProgress((progress) => {
    pull = progress.finished ? null : progress;
    renderPull();
    if (progress.error) toast(progress.error, "error");
    else if (progress.finished) toast(`${progress.id} is ready`);
    if (progress.finished) void checkRewriteServer().catch(() => undefined);
  });

  store.subscribe((next) => {
    if (next.rewrite.url !== server) {
      server = next.rewrite.url;
      // The old server's list says nothing about the new one: offer the
      // download until the new server answers.
      reach = { reachable: false, models: [] };
      if (element.isConnected) void checkRewriteServer().catch(() => undefined);
    }
    renderPullButton();
  });

  const element = createElement("div", { className: "page models" }, [
    pageHeader("Models", "Everything runs on this computer."),
    section(
      "Speech models",
      "Dictation hears your words while you talk, so the text is ready almost as soon as you stop. " +
        "A larger model reviews the day's dictations overnight to learn your corrections.",
      [cards, device],
    ),
    section("Language model", "", [language]),
  ]);

  return {
    element,
    async show() {
      const requestId = ++latestStatusRequestId;
      const [list, status, settings] = await Promise.all([
        api.models(),
        api.getStatus(),
        store.load(),
      ]);
      models = list;
      renderCards();
      renderDevice(settings, status);
      renderLanguage(settings, status, requestId === latestStatusRequestId);
      startHeartbeat();
    },
  };
}
