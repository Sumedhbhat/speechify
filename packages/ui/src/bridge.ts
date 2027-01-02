import { invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import type { Event } from "./bindings/Event.ts"
import type { Numbered } from "./bindings/Numbered.ts"
import type { Snapshot } from "./bindings/Snapshot.ts"

const eventName = "speechify://event"

export interface Handlers {
  readonly onEvent: (event: Event) => void
  readonly onFailure: (message: string) => void
}

export const describe = (cause: unknown) => cause instanceof Error ? cause.message : String(cause)

export const connect = async ({ onEvent, onFailure }: Handlers) => {
  let early: Array<Numbered> | undefined = []
  let after = 0
  const deliver = ({ seq, event }: Numbered) => {
    if (seq > after) onEvent(event)
  }
  const unlisten = await listen<Numbered>(eventName, ({ payload }) => early ? early.push(payload) : deliver(payload))
  try {
    const snapshot = await invoke<Snapshot>("replay")
    snapshot.events.forEach(onEvent)
    after = snapshot.seq
    early.forEach(deliver)
    early = undefined
  } catch (cause) {
    unlisten()
    onFailure(`The window could not reach Speechify: ${describe(cause)}`)
  }
  return unlisten
}
