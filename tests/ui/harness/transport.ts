import { emit } from "@tauri-apps/api/event"
import { mockIPC } from "@tauri-apps/api/mocks"

interface Connection {
  readonly url: string
  readonly label: string
  readonly holdReplay: boolean
}

declare global {
  interface Window {
    speechifyHarness: Connection
    speechifyReleaseReplay: () => void
  }
}

const { url, label, holdReplay } = window.speechifyHarness

const replayReleased = new Promise<void>((release) => {
  window.speechifyReleaseReplay = release
})

const invoke = async (cmd: string, args: unknown) => {
  if (cmd === "replay" && holdReplay) await replayReleased
  const response = await fetch(`${url}/ipc/${label}`, { method: "POST", body: JSON.stringify({ cmd, args }) })
  const body: unknown = await response.json()
  if (!response.ok) throw body
  return body
}

mockIPC(invoke, { shouldMockEvents: true })

new EventSource(`${url}/events`).addEventListener("message", ({ data }) => {
  void emit("speechify://event", JSON.parse(String(data)))
})
