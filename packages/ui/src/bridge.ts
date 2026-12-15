import { invoke } from "@tauri-apps/api/core"
import { listen, type UnlistenFn } from "@tauri-apps/api/event"
import type { Event } from "./bindings/Event.ts"

const eventName = "speechify://event"

export const connect = async (onEvent: (event: Event) => void): Promise<UnlistenFn> => {
  const unlisten = await listen<Event>(eventName, ({ payload }) => onEvent(payload))
  const earlier = await invoke<Array<Event>>("replay")
  earlier.forEach(onEvent)
  return unlisten
}
