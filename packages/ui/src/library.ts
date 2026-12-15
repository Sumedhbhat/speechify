import { invoke } from "@tauri-apps/api/core"
import type { Entry } from "./bindings/Entry.ts"
import type { Settings } from "./bindings/Settings.ts"

export const loadHistory = () => invoke<Array<Entry>>("history")

export const loadSettings = () => invoke<Settings>("settings")

export const saveSettings = (settings: Settings) => invoke<void>("set_settings", { settings })
