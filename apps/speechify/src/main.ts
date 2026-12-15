import { Recognizer, run } from "@speechify/core"
import { Desktop } from "@speechify/os"
import { Effect, Fiber, Layer } from "effect"

const modelPath = process.argv[2] ?? process.env.SPEECHIFY_MODEL
if (!modelPath) {
  console.error("usage: npm start -- <model.gguf>   (or set SPEECHIFY_MODEL)")
  process.exit(2)
}

const fiber = Effect.runFork(
  run.pipe(
    Effect.provide(Layer.mergeAll(Recognizer.layer(modelPath), Desktop)),
    Effect.catch((error) => Effect.logError(error).pipe(Effect.andThen(Effect.sync(() => (process.exitCode = 1)))))
  )
)

process.once("SIGINT", () => {
  process.stdout.write("\n")
  Effect.runFork(Fiber.interrupt(fiber))
})
