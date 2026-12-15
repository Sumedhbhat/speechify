import {
  defaultSettings,
  describe,
  Entry,
  entryFor,
  Library,
  PlatformError,
  Settings,
} from "@speechify/core";
import { Effect, Layer, Option, Ref, Schema } from "effect";
import { appendFile, mkdir, readFile, rename, writeFile } from "node:fs/promises";
import { join } from "node:path";

const settingsFile = "settings.json";
const historyFile = "history.jsonl";

const decodeSettings = Schema.decodeUnknownOption(Schema.fromJsonString(Settings));
const decodeEntry = Schema.decodeUnknownOption(Schema.fromJsonString(Entry));
const encodeEntry = Schema.encodeSync(Schema.fromJsonString(Entry));

const attempt = <A>(what: string, run: () => Promise<A>) =>
  Effect.tryPromise({
    try: run,
    catch: (cause) => new PlatformError({ message: `${what}: ${describe(cause)}` }),
  });

const isMissing = (error: PlatformError) => error.message.includes("ENOENT");

const readOrEmpty = (path: string) =>
  attempt(`reading ${path}`, () => readFile(path, "utf8")).pipe(
    Effect.catchIf(isMissing, () => Effect.succeed("")),
  );

const writeWhole = (path: string, contents: string) =>
  attempt(`writing ${path}`, async () => {
    await writeFile(`${path}.partial`, contents);
    await rename(`${path}.partial`, path);
  });

export const LibraryIn = (dir: string) =>
  Layer.effect(
    Library,
    Effect.gen(function* () {
      yield* attempt(`creating ${dir}`, () => mkdir(dir, { recursive: true }));
      const saved = yield* readOrEmpty(join(dir, settingsFile));
      const settings = yield* Ref.make(
        Option.getOrElse(decodeSettings(saved), () => defaultSettings),
      );
      return {
        settings: Ref.get(settings),
        setSettings: (next: Settings) =>
          writeWhole(join(dir, settingsFile), JSON.stringify(next, null, 2)).pipe(
            Effect.andThen(Ref.set(settings, next)),
          ),
        record: (text: string) => {
          const entry = entryFor(text, Date.now());
          return attempt("saving the dictation", () =>
            appendFile(join(dir, historyFile), `${encodeEntry(entry)}\n`),
          ).pipe(Effect.as(entry));
        },
        history: (newest: number) =>
          Effect.map(readOrEmpty(join(dir, historyFile)), (lines) =>
            lines
              .split("\n")
              .flatMap((line) => Option.toArray(decodeEntry(line)))
              .toReversed()
              .slice(0, newest),
          ),
      };
    }),
  );
