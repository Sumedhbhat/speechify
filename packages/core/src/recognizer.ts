import { Context, Data, Effect, Layer, Stream } from "effect"
import { TranscribeModel, type StreamText } from "transcribe-cpp"

export class RecognizerError extends Data.TaggedError("RecognizerError")<{ readonly cause: unknown }> {}

const attempt = <A>(run: () => Promise<A>) => Effect.tryPromise({ try: run, catch: (cause) => new RecognizerError({ cause }) })

export class Recognizer extends Context.Service<
  Recognizer,
  {
    readonly transcribe: <E>(
      audio: Stream.Stream<Float32Array, E>,
      onText: (text: StreamText) => Effect.Effect<void>
    ) => Effect.Effect<string, E | RecognizerError>
  }
>()("Recognizer") {
  static layer = (modelPath: string) =>
    Layer.effect(
      Recognizer,
      Effect.gen(function* () {
        const model = yield* Effect.acquireRelease(
          attempt(() => TranscribeModel.load(modelPath)),
          (model) => Effect.sync(() => model.dispose())
        )
        const session = yield* Effect.acquireRelease(
          Effect.sync(() => model.createSession()),
          (session) => Effect.sync(() => session.dispose())
        )
        const transcribe = <E>(
          audio: Stream.Stream<Float32Array, E>,
          onText: (text: StreamText) => Effect.Effect<void>
        ) =>
          Effect.gen(function* () {
            const stream = yield* Effect.acquireRelease(
              attempt(() => session.stream({ commitPolicy: "stable_prefix" })),
              (stream) => Effect.sync(() => stream.reset())
            )
            yield* Stream.runForEach(audio, (chunk) =>
              attempt(() => stream.feed(chunk)).pipe(Effect.andThen(() => onText(stream.text)))
            )
            yield* attempt(() => stream.finalize())
            const { committed, tentative } = stream.text
            return (committed + tentative).trim()
          }).pipe(Effect.scoped)
        return { transcribe }
      })
    )
}
