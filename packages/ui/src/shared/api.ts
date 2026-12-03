// The contract between the UI and the Rust shell. Every type here mirrors a
// serde type in `core/`, `application/` or `desktop/`; every function is one
// Tauri command.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Style = "formal" | "casual" | "very_casual" | "excited";
export type Category =
  "personal" | "work" | "email" | "code" | "terminal" | "assistant" | "document" | "other";
export type Outcome = "pasted" | "copied" | "cancelled" | "failed";

export interface Settings {
  hotkeys: {
    push_to_talk: string;
    hands_free: string;
    command: string;
    paste_last: string;
    copy_last: string;
    cancel: string;
  };
  styles: { personal: Style; work: Style; email: Style; other: Style };
  speech: {
    device: string;
    language: string;
    remote_url: string;
    remote_key: string;
    remote_model: string;
  };
  rewrite: {
    level: "none" | "light" | "medium";
    enabled: boolean;
    url: string;
    key: string;
    model: string;
    timeout_ms: number;
    min_words: number;
  };
  teacher: {
    enabled: boolean;
    hour: number;
    rewrite_model: string;
    learn_after: number;
    batch: number;
  };
  spelling: "indian" | "american";
  numbers: "indian" | "international";
  microphone: string;
  sounds: boolean;
  mute_while_dictating: boolean;
  show_bar_always: boolean;
  launch_at_login: boolean;
  retention: "keep" | "day" | "never";
  keep_audio: boolean;
  auto_learn: boolean;
  press_enter: boolean;
  theme: string;
}

export interface Dictation {
  id: number;
  created_at: number;
  offset_min: number;
  app: string;
  process: string;
  title: string;
  category: Category;
  command: boolean;
  duration_ms: number;
  speech_ms: number;
  raw: string;
  text: string;
  words: number;
  rewritten: boolean;
  speech_model: string;
  rewrite_model: string;
  asr_ms: number;
  rewrite_ms: number;
  total_ms: number;
  outcome: Outcome;
  fixes: number;
  audio: string;
  edited: string | null;
  teacher_raw: string | null;
  teacher_text: string | null;
  teacher_wer: number | null;
  reviewed_at: number | null;
  flagged: boolean;
  trace: Span[];
}

export type Stage =
  | "stop"
  | "load"
  | "speech"
  | "settle"
  | "cleanup"
  | "paste"
  | "detect"
  | "scan"
  | "piece"
  | "feed"
  | "model";

export interface ModelTime {
  load_ms?: number;
  prompt_ms?: number;
  answer_ms?: number;
  prompt_tokens?: number;
  answer_tokens?: number;
}

export interface Span {
  stage: Stage;
  at_ms: number;
  ms: number;
  chunk?: number;
  audio_ms?: number;
  words?: number;
  model?: ModelTime;
}

export interface Word {
  id: number;
  heard: string;
  term: string;
  source: string;
  hits: number;
}
export interface Replacement {
  from: string;
  to: string;
}
export interface Suggestion {
  id: number;
  heard: string;
  term: string;
  count: number;
}
export interface Snippet {
  id: number;
  trigger: string;
  expansion: string;
  hits: number;
}
export interface Note {
  id: number;
  title: string;
  body: string;
  updated_at: number;
}
export interface Rule {
  pattern: string;
  category: Category;
}

export interface Day {
  date: string;
  words: number;
  band: number; // 0..4
}
export interface Share {
  name: string;
  words: number;
  dictations: number;
  share: number;
}
export interface Insights {
  words: number;
  dictations: number;
  minutes_spoken: number;
  wpm: number;
  minutes_saved: number;
  fixes: number;
  today_words: number;
  week_words: number;
  streak: number;
  longest_streak: number;
  active_days: number;
  days: Day[]; // oldest first, starts on a Monday
  apps: Share[];
  categories: Share[];
  hours: number[];
  weekdays: number[]; // 7 entries, Monday first
  median_ms: number;
  p95_ms: number;
  rewritten_share: number;
  accuracy: number | null; // reserved for validated accuracy; always null for now
  teacher_agreement: number | null;
  reviewed: number;
}

export interface SpeechModel {
  id: string;
  name: string;
  bytes: number;
  notes: string;
  wants_gpu: boolean;
  streaming: boolean;
  installed: boolean;
  active: boolean;
  teacher: boolean;
}

export interface Status {
  version: string;
  platform: "windows" | "macos" | "linux";
  wayland: boolean;
  shortcuts: boolean; // global shortcuts work; false on Wayland, or on a Mac without Accessibility
  updates: boolean;
  speech_ready: boolean;
  speech_device: string;
  speech_error: string;
  rewrite_reachable: boolean;
  rewrite_models: string[];
  microphones: string[];
}

export interface Update {
  version: string;
  notes: string;
}

export interface RewriteStatus {
  reachable: boolean;
  models: string[];
}

export interface TeacherReport {
  reviewed: number;
  skipped: number;
  average_wer: number | null;
  learned: Replacement[];
  pending: number;
  examples: number;
}
export interface TeacherStatus {
  running: boolean;
  last_run: number | null;
  report: TeacherReport | null;
  waiting: number;
}

export type Bar =
  | { state: "idle" }
  | { state: "listening"; command: boolean; locked: boolean }
  | { state: "processing" }
  | { state: "done"; words: number }
  | { state: "card"; text: string; message: string }
  | { state: "notice"; message: string; error: boolean; undo: boolean };

export interface Progress {
  id: string;
  done: number;
  total: number;
  finished: boolean;
  error: string;
}

export type BarAction = "click" | "cancel" | "undo" | "dismiss";

// Commands reject with a plain sentence (string) meant to be shown as is.
export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  pauseShortcuts: (paused: boolean) => invoke<void>("pause_shortcuts", { paused }),
  getStatus: () => invoke<Status>("get_status"),
  checkUpdate: () => invoke<Update | null>("check_update"),
  /** Replaces the app with the newest release and restarts; resolves only on failure. */
  installUpdate: () => invoke<void>("install_update"),

  history: (search: string, limit: number, offset: number) =>
    invoke<Dictation[]>("history", { search, limit, offset }),
  editDictation: (id: number, text: string) =>
    invoke<Replacement[]>("edit_dictation", { id, text }),
  /** `null` clears all history. */
  deleteDictations: (ids: number[] | null) => invoke<void>("delete_dictations", { ids }),
  flagDictation: (id: number, flagged: boolean) => invoke<void>("flag_dictation", { id, flagged }),
  dictationAudio: (id: number) => invoke<string>("dictation_audio", { id }),
  copyText: (text: string) => invoke<void>("copy_text", { text }),

  getInsights: () => invoke<Insights>("get_insights"),

  dictionary: () => invoke<Word[]>("dictionary"),
  addWord: (heard: string, term: string) => invoke<void>("add_word", { heard, term }),
  removeWord: (id: number) => invoke<void>("remove_word", { id }),
  suggestions: () => invoke<Suggestion[]>("suggestions"),
  resolveSuggestion: (id: number, accept: boolean) =>
    invoke<void>("resolve_suggestion", { id, accept }),

  snippets: () => invoke<Snippet[]>("snippets"),
  saveSnippet: (id: number | null, trigger: string, expansion: string) =>
    invoke<number>("save_snippet", { id, trigger, expansion }),
  deleteSnippet: (id: number) => invoke<void>("delete_snippet", { id }),

  notes: () => invoke<Note[]>("notes"),
  saveNote: (id: number | null, title: string, body: string) =>
    invoke<number>("save_note", { id, title, body }),
  deleteNote: (id: number) => invoke<void>("delete_note", { id }),

  rules: () => invoke<Rule[]>("rules"),
  saveRules: (rules: Rule[]) => invoke<void>("save_rules", { rules }),

  models: () => invoke<SpeechModel[]>("models"),
  /** Progress arrives on the "model-progress" event. */
  downloadModel: (id: string) => invoke<void>("download_model", { id }),
  cancelDownload: (id: string) => invoke<void>("cancel_download", { id }),
  deleteModel: (id: string) => invoke<void>("delete_model", { id }),
  pullRewriteModel: (model: string) => invoke<void>("pull_rewrite_model", { model }),
  rewriteStatus: () => invoke<RewriteStatus>("rewrite_status"),

  teacherStatus: () => invoke<TeacherStatus>("teacher_status"),
  /** Starts a review now; "teacher-finished" fires when it ends. */
  runTeacher: () => invoke<void>("run_teacher"),
  exportTraining: () => invoke<string>("export_training"),
  exportDiagnostics: () => invoke<string>("export_diagnostics"),

  tryFormat: (text: string, app: string) => invoke<string>("try_format", { text, app }),

  barAction: (action: BarAction) => invoke<void>("bar_action", { action }),
  barHit: (rects: number[][]) => invoke<void>("bar_hit", { rects }),
  openMain: (page: string) => invoke<void>("open_main", { page }),
};

export const events = {
  bar: (handler: (bar: Bar) => void) => on<Bar>("bar", handler),
  level: (handler: (level: number) => void) => on<number>("level", handler),
  barHover: (handler: (over: boolean) => void) => on<boolean>("bar-hover", handler),
  historyChanged: (handler: () => void) => on<null>("history-changed", () => handler()),
  modelProgress: (handler: (progress: Progress) => void) => on<Progress>("model-progress", handler),
  rewriteProgress: (handler: (progress: Progress) => void) =>
    on<Progress>("rewrite-progress", handler),
  teacherFinished: (handler: (result: { report: TeacherReport | null; error: string }) => void) =>
    on<{ report: TeacherReport | null; error: string }>("teacher-finished", handler),
  navigate: (handler: (page: string) => void) => on<string>("navigate", handler),
};

function on<T>(name: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(name, (event) => handler(event.payload));
}
