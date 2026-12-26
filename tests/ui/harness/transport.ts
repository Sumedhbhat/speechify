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
    speechifyReplayAnswered?: boolean
  }
}

const { url, label, holdReplay } = window.speechifyHarness

const replayReleased = new Promise<void>((release) => {
  window.speechifyReleaseReplay = release
})

const events = new EventSource(`${url}/events`)
const subscribed = new Promise((resolve) => events.addEventListener("open", resolve, { once: true }))
events.addEventListener("message", ({ data }) => {
  void emit("speechify://event", JSON.parse(String(data)))
})

const invoke = async (cmd: string, args: unknown) => {
  await subscribed
  const response = await fetch(`${url}/ipc/${label}`, { method: "POST", body: JSON.stringify({ cmd, args }) })
  const body: unknown = await response.json()
  if (cmd === "replay" && holdReplay) {
    window.speechifyReplayAnswered = true
    await replayReleased
  }
  if (!response.ok) throw body
  return body
}

mockIPC(invoke, { shouldMockEvents: true })
