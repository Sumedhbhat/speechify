import type { api, events } from "./api";
import type { SettingsStore } from "./settings";

export type Api = typeof api;
export type Events = typeof events;

export interface Deps {
  api: Api;
  events: Events;
  settings: SettingsStore;
  navigate: (page: string) => void;
}

export interface Page {
  el: HTMLElement;
  show(): Promise<void>;
}
