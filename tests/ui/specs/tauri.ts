import type { Page } from "@playwright/test"
import type { Event } from "../../../packages/ui/src/bindings/Event.ts"

const speechifyEvent = "speechify://event"

declare global {
  interface Window {
    speechifyEmit: (event: Event) => void
  }
}

const fakeTauri = ({ replay, eventName }: { replay: Array<Event>; eventName: string }) => {
  const callbacks = new Map<number, (message: unknown) => void>()
  const listeners = new Map<string, Array<number>>()
  let nextId = 1

  const commands: Record<string, (args: Record<string, unknown>) => unknown> = {
    replay: () => replay,
    "plugin:event|listen": ({ event, handler }) => {
      const handlers = listeners.get(event as string) ?? []
      listeners.set(event as string, [...handlers, handler as number])
      return handler
    },
    "plugin:event|unlisten": () => undefined
  }

  Object.assign(window, {
    __TAURI_INTERNALS__: {
      transformCallback: (callback: (message: unknown) => void) => {
        const id = nextId++
        callbacks.set(id, callback)
        return id
      },
      unregisterCallback: (id: number) => callbacks.delete(id),
      invoke: async (command: string, args: Record<string, unknown> = {}) => {
        const handle = commands[command]
        if (!handle) throw new Error(`the fake Tauri has no command ${command}`)
        return handle(args)
      }
    },
    __TAURI_EVENT_PLUGIN_INTERNALS__: {
      unregisterListener: (event: string, id: number) =>
        listeners.set(event, (listeners.get(event) ?? []).filter((handler) => handler !== id))
    },
    speechifyEmit: (payload: Event) => {
      for (const id of listeners.get(eventName) ?? []) callbacks.get(id)?.({ event: eventName, id, payload })
    }
  })
}

export const openApp = async (page: Page, replay: Array<Event> = []) => {
  await page.addInitScript(fakeTauri, { replay, eventName: speechifyEvent })
  await page.goto("/")
}

export const emit = (page: Page, event: Event) => page.evaluate((payload) => window.speechifyEmit(payload), event)
