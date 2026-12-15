import { Clock, Deferred, Effect, Option, Ref, Stream } from "effect"
import { Feedback, Keys, Microphone, Paste } from "./platform.ts"
import { Recognizer } from "./recognizer.ts"

const shortestPressMs = 300

const dictate = (released: Deferred.Deferred<number>, feedback: Feedback["Service"]) =>
  Effect.gen(function* () {
    const microphone = yield* Microphone
    const recognizer = yield* Recognizer
    const paste = yield* Paste
    const startedAt = yield* Clock.currentTimeMillis
    const recording = yield* microphone.open
    yield* Deferred.await(released).pipe(Effect.andThen(recording.stop), Effect.forkScoped)
    const text = yield* recognizer.transcribe(recording.audio, (text) => feedback.report({ _tag: "Heard", text }))
    const releasedAt = yield* Deferred.await(released)
    if (releasedAt - startedAt < shortestPressMs) return
    yield* feedback.report({ _tag: "Finished", text })
    if (text !== "") yield* paste.paste(text)
  }).pipe(
    Effect.scoped,
    Effect.catch((error) => feedback.report({ _tag: "Failed", error }))
  )

export const run = Effect.gen(function* () {
  const keys = yield* Keys
  const feedback = yield* Feedback
  const current = yield* Ref.make(Option.none<Deferred.Deferred<number>>())
  yield* feedback.report({ _tag: "Ready" })
  yield* Stream.runForEach(keys.rightShift, (event) =>
    Effect.gen(function* () {
      const active = yield* Ref.get(current)
      if (event === "up") {
        if (Option.isSome(active)) yield* Deferred.succeed(active.value, yield* Clock.currentTimeMillis)
        return
      }
      if (Option.isSome(active)) return
      const released = yield* Deferred.make<number>()
      yield* Ref.set(current, Option.some(released))
      yield* dictate(released, feedback).pipe(Effect.ensuring(Ref.set(current, Option.none())), Effect.forkScoped)
    })
  )
}).pipe(Effect.scoped)
