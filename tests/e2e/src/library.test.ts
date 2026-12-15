import { Feedback, Library, remembering, TextPipeline } from "@speechify/core";
import { LibraryIn } from "@speechify/os/library";
import { Effect, Layer } from "effect";
import assert from "node:assert/strict";
import { appendFileSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

const freshDir = () => mkdtempSync(join(tmpdir(), "speechify-library-"));

const inLibrary = <A, E>(dir: string, effect: Effect.Effect<A, E, Library>) =>
  Effect.runPromise(effect.pipe(Effect.provide(LibraryIn(dir))));

const ignore: Feedback["Service"] = { report: () => Effect.void };

test("finished dictations are kept newest first", async () => {
  const dir = freshDir();
  const history = await inLibrary(
    dir,
    Effect.gen(function* () {
      const feedback = remembering(yield* Library, ignore);
      yield* feedback.report({ _tag: "Finished", text: "First note." });
      yield* feedback.report({ _tag: "Cancelled" });
      yield* feedback.report({ _tag: "Finished", text: "" });
      yield* feedback.report({ _tag: "Finished", text: "Second note has four words." });
      return yield* (yield* Library).history(10);
    }),
  );
  assert.deepEqual(
    history.map((entry) => entry.text),
    ["Second note has four words.", "First note."],
  );
  assert.equal(history[0]?.words, 5);
});

test("settings are saved and turn cleanup off", async () => {
  const dir = freshDir();
  await inLibrary(
    dir,
    Effect.gen(function* () {
      const library = yield* Library;
      yield* library.setSettings({ cleanup: false, bar: true });
    }),
  );
  const raw = "Um, I I think so.";
  const cleaned = await inLibrary(
    dir,
    Effect.gen(function* () {
      const pipeline = yield* TextPipeline;
      return yield* pipeline.clean(raw);
    }).pipe(Effect.provide(Layer.provide(TextPipeline.followingSettings, LibraryIn(dir)))),
  );
  assert.equal(cleaned, raw);
});

test("a damaged history line loses only itself", async () => {
  const dir = freshDir();
  const history = await inLibrary(
    dir,
    Effect.gen(function* () {
      const library = yield* Library;
      yield* library.record("Before the crash.");
      appendFileSync(join(dir, "history.jsonl"), '{"text":"cut of');
      yield* library.record("After the crash.");
      return yield* library.history(10);
    }),
  );
  assert.deepEqual(
    history.map((entry) => entry.text),
    ["After the crash.", "Before the crash."],
  );
});
