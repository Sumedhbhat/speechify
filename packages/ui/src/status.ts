import type { Event } from "./bindings/Event.ts"
import type { Timing } from "./bindings/Timing.ts"
import type { Transcript } from "./bindings/Transcript.ts"

export type Phase = "starting" | "downloading" | "loading" | "ready" | "listening" | "polishing" | "failed"

export interface Status {
  readonly phase: Phase
  readonly progress?: number
  readonly live?: Transcript
  readonly last?: string
  readonly error?: string
  readonly notice?: string
  readonly timing?: Timing
  readonly finished: number
}

export const initial: Status = { phase: "starting", finished: 0 }

const settledPhases: ReadonlyArray<Phase> = ["ready", "listening", "polishing"]

const withoutTiming = <T extends { readonly timing?: unknown }>({ timing: _timing, ...rest }: T) => rest

export const next = (status: Status, event: Event): Status => {
  const { live: _live, error: _error, notice: _notice, ...rest } = status
  switch (event.kind) {
    case "Downloading": {
      const { progress: _progress, ...withoutProgress } = rest
      const { received, total } = event.data
      return total > 0
        ? { ...withoutProgress, phase: "downloading", progress: received / total }
        : { ...withoutProgress, phase: "downloading" }
    }
    case "Loading":
      return { ...rest, phase: "loading" }
    case "Ready":
      return { ...rest, phase: "ready" }
    case "Heard":
      return { ...rest, phase: "listening", live: event.data }
    case "Polishing":
      return { ...status, phase: "polishing" }
    case "Unpolished":
      return { ...status, notice: event.data }
    case "Timed":
      return { ...status, timing: event.data }
    case "Finished":
      return {
        ...withoutTiming(rest),
        phase: "ready",
        last: event.data,
        finished: status.finished + (event.data === "" ? 0 : 1)
      }
    case "Cancelled":
      return { ...rest, phase: "ready" }
    case "Failed":
      return { ...rest, phase: settledPhases.includes(status.phase) ? "ready" : "failed", error: event.data }
  }
}
