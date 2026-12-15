import { CommandLine, describe } from "@speechify/core";
import { Effect, Schema, Stream } from "effect";
import { createInterface } from "node:readline";

const decodeLine = Schema.decodeUnknownEffect(CommandLine);

const lines = Stream.fromAsyncIterable(
  createInterface({ input: process.stdin, crlfDelay: Infinity }),
  (cause) => new Error(`reading commands: ${describe(cause)}`),
);

export const commands = lines.pipe(
  Stream.mapEffect((line) =>
    decodeLine(line).pipe(
      Effect.map((command) => [command]),
      Effect.catch((error) =>
        Effect.sync(() => {
          console.error(`speechify: ignoring a command that does not decode: ${error.message}`);
          return [];
        }),
      ),
    ),
  ),
  Stream.flattenIterable,
);
