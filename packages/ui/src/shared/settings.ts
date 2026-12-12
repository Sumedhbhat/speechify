import type { Settings } from "./api";
import type { Api } from "./deps";
import { errorText } from "./ui";

export interface SettingsStore {
  load(): Promise<Settings>;
  update(change: (settings: Settings) => void): Promise<string>;
  subscribe(listener: (settings: Settings) => void): void;
  settled(): Promise<Settings>;
}

export function createSettingsStore(
  api: Pick<Api, "getSettings" | "saveSettings">,
  onSaved: () => void,
  onError: (message: string) => void,
): SettingsStore {
  let loaded: Promise<Settings> | null = null;
  let queue: Promise<unknown> = Promise.resolve();
  const listeners: ((settings: Settings) => void)[] = [];

  const load = () => {
    loaded ??= api.getSettings().catch((error: unknown) => {
      loaded = null;
      throw error;
    });
    return loaded;
  };

  const save = async (change: (settings: Settings) => void) => {
    let updatedSettings: Settings;
    try {
      updatedSettings = JSON.parse(JSON.stringify(await load())) as Settings;
      change(updatedSettings);
      await api.saveSettings(updatedSettings);
      loaded = Promise.resolve(updatedSettings);
    } catch (error) {
      const message = errorText(error);
      onError(message);
      return message;
    }
    for (const listener of listeners) {
      try {
        listener(updatedSettings);
      } catch (error) {
        console.error(error);
      }
    }
    onSaved();
    return "";
  };

  return {
    load,
    update(change) {
      const result = queue.then(() => save(change));
      queue = result;
      return result;
    },
    subscribe(listener) {
      listeners.push(listener);
    },
    settled() {
      return queue.then(load);
    },
  };
}
