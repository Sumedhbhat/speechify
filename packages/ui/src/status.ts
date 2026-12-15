import type { Event } from "./bindings/Event.ts"
import type { Transcript } from "./bindings/Transcript.ts"

export type Phase = "starting" | "downloading" | "loading" | "ready" | "listening" | "failed"

export interface Status {
  readonly phase: Phase
  readonly progress?: number
  readonly live?: Transcript
  readonly last?: string
  readonly error?: string
}

export const initial: Status = { phase: "starting" }

const settledPhases: ReadonlyArray<Phase> = ["ready", "listening"]

export const next = (status: Status, event: Event): Status => {
  const { live: _live, error: _error, ...rest } = status
  switch (event.kind) {
    case "Downloading":
      return { ...rest, phase: "downloading", progress: event.data.total ? event.data.received / event.data.total : 0 }
    case "Loading":
      return { ...rest, phase: "loading" }
    case "Ready":
      return { ...rest, phase: "ready" }
    case "Heard":
      return { ...rest, phase: "listening", live: event.data }
    case "Finished":
      return { ...rest, phase: "ready", last: event.data }
    case "Cancelled":
      return { ...rest, phase: "ready" }
    case "Failed":
      return { ...rest, phase: settledPhases.includes(status.phase) ? "ready" : "failed", error: event.data }
  }
}
