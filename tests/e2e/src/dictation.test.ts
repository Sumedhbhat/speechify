import assert from "node:assert/strict"
import { test } from "node:test"
import { Recognizer, run } from "@speechify/core"
import { Effect, Layer } from "effect"
import { clips } from "./clips.ts"
import { replay } from "./replay.ts"
import { model } from "./model.ts"
import { errorRate } from "./words.ts"

const mostWordsWrong = 0.15

test("dictating recorded speech pastes what was said", async () => {
  const scenario = Effect.gen(function* () {
    const { platform, dictate } = yield* replay
    yield* run.pipe(Effect.provide(Layer.merge(platform, Recognizer.layer(model.path))), Effect.forkScoped)
    return yield* Effect.forEach(clips, (clip) =>
      Effect.map(dictate(clip), (pasted) => ({ clip, pasted, wrong: errorRate(clip.transcript, pasted) }))
    )
  }).pipe(Effect.scoped)
  const results = await Effect.runPromise(scenario)
  for (const { clip, pasted, wrong } of results) console.log(`${wrong.toFixed(2)} ${clip.transcript} | ${pasted}`)
  const average = results.reduce((sum, { wrong }) => sum + wrong, 0) / results.length
  assert.ok(average <= mostWordsWrong, `average word error rate ${average.toFixed(2)} is above ${mostWordsWrong}`)
})
