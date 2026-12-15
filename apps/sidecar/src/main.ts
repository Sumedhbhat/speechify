import { runMain } from "@effect/platform-node-shared/NodeRuntime";
import { describe, Feedback, start } from "@speechify/core";
import { Desktop, ModelsIn } from "@speechify/os";
import * as TranscribeCpp from "@speechify/transcribe-cpp";
import { Config, Effect, Layer, Stream } from "effect";
import { makeBridge } from "./bridge.ts";
import { commands } from "./commands.ts";

const program = Effect.gen(function* () {
  const bridge = yield* makeBridge;
  const modelsDir = yield* Config.NonEmptyString("SPEECHIFY_MODELS");
  const platform = Layer.mergeAll(
    Desktop,
    ModelsIn(modelsDir),
    Layer.succeed(Feedback, { report: bridge.report }),
  );
  const dictation = start(TranscribeCpp.layer).pipe(
    Effect.provide(platform),
    Effect.catch((error) => bridge.report({ _tag: "Failed", message: describe(error) })),
    Effect.andThen(Effect.never),
  );
  const serveCommands = Stream.runForEach(commands, bridge.handle);
  yield* Effect.raceFirst(serveCommands, dictation);
});

runMain(program);
