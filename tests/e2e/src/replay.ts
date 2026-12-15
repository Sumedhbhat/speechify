import { Feedback, type KeyEvent, Keys, Microphone, Paste } from "@speechify/core"
import { Cause, Deferred, Effect, Layer, Queue, Ref, Stream } from "effect"
import { type Clip, samples } from "./clips.ts"

const chunkSamples = 2_560
const shortestPress = "300 millis"

const chunks = (audio: Float32Array) =>
  Array.from({ length: Math.ceil(audio.length / chunkSamples) }, (_, i) =>
    audio.subarray(i * chunkSamples, (i + 1) * chunkSamples)
  )

export const replay = Effect.gen(function* () {
  const keys = yield* Queue.unbounded<KeyEvent, Cause.Done>()
  const pastes = yield* Queue.unbounded<string>()
  const playing = yield* Ref.make<{ audio: Float32Array; heard: Deferred.Deferred<void> }>({ audio: new Float32Array(), heard: yield* Deferred.make<void>() })

  const platform = Layer.mergeAll(
    Layer.succeed(Keys, { rightShift: Stream.fromQueue(keys) }),
    Layer.succeed(Microphone, {
      open: Effect.map(Ref.get(playing), ({ audio, heard }) => ({
        audio: Stream.fromIterable(chunks(audio)).pipe(
          Stream.concat(Stream.fromEffect(Deferred.succeed(heard, undefined)).pipe(Stream.drain))
        ),
        stop: Effect.void
      }))
    }),
    Layer.succeed(Paste, { paste: (text: string) => Queue.offer(pastes, text) }),
    Layer.succeed(Feedback, {
      report: (event) => (event._tag === "Failed" ? Queue.offer(pastes, `failed: ${event.error}`) : Effect.void)
    })
  )

  const dictate = (clip: Clip) =>
    Effect.gen(function* () {
      const heard = yield* Deferred.make<void>()
      yield* Ref.set(playing, { audio: samples(clip), heard })
      yield* Queue.offer(keys, "down")
      yield* Deferred.await(heard)
      yield* Effect.sleep(shortestPress)
      yield* Queue.offer(keys, "up")
      return yield* Queue.take(pastes)
    })

  return { platform, dictate }
})
