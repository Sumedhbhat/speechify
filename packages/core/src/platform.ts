import { Context, Data, type Effect, type Scope, type Stream } from "effect"
import type { StreamText } from "transcribe-cpp"

export class PlatformError extends Data.TaggedError("PlatformError")<{ readonly cause: unknown }> {}

export type KeyEvent = "down" | "up"

export interface Recording {
  readonly audio: Stream.Stream<Float32Array, PlatformError>
  readonly stop: Effect.Effect<void>
}

export type Event =
  | { readonly _tag: "Ready" }
  | { readonly _tag: "Heard"; readonly text: StreamText }
  | { readonly _tag: "Finished"; readonly text: string }
  | { readonly _tag: "Failed"; readonly error: unknown }

export class Keys extends Context.Service<Keys, { readonly rightShift: Stream.Stream<KeyEvent> }>()("Keys") {}

export class Microphone extends Context.Service<
  Microphone,
  { readonly open: Effect.Effect<Recording, PlatformError, Scope.Scope> }
>()("Microphone") {}

export class Paste extends Context.Service<
  Paste,
  { readonly paste: (text: string) => Effect.Effect<void, PlatformError> }
>()("Paste") {}

export class Feedback extends Context.Service<Feedback, { readonly report: (event: Event) => Effect.Effect<void> }>()(
  "Feedback"
) {}
