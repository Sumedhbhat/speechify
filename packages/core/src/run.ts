import { Clock, Deferred, Effect, Option, Ref, Semaphore, Stream } from "effect";
import { dictate } from "./dictate.ts";
import { Library } from "./library.ts";
import { Feedback, type KeyEvent, Keys } from "./platform.ts";
import { idle, type Mode, pressed, released } from "./trigger.ts";

export const run = Effect.gen(function* () {
  const keys = yield* Keys;
  const feedback = yield* Feedback;
  const library = yield* Library;
  const pasting = yield* Semaphore.make(1);
  const trigger = yield* Ref.make(idle);
  const active = yield* Ref.make(Option.none<Deferred.Deferred<number>>());

  const start = (mode: Mode, now: number) =>
    Effect.gen(function* () {
      const { cleanup } = yield* library.settings;
      const stopped = yield* Deferred.make<number>();
      yield* Ref.set(active, Option.some(stopped));
      yield* dictate({
        pressedAt: now,
        released: stopped,
        pasting,
        cleanup,
        cancelsShortPress: mode === "hold",
      }).pipe(
        Effect.catch((error) => feedback.report({ _tag: "Failed", message: error.message })),
        Effect.forkScoped,
      );
    });

  const stop = (now: number) =>
    Effect.gen(function* () {
      const current = yield* Ref.getAndSet(active, Option.none());
      if (Option.isSome(current)) yield* Deferred.succeed(current.value, now);
    });

  const handle = (event: KeyEvent) =>
    Effect.gen(function* () {
      const settings = yield* library.settings;
      if (event.key !== settings.key) return;
      const now = yield* Clock.currentTimeMillis;
      const state = yield* Ref.get(trigger);
      const [next, action] =
        event.phase === "down" ? pressed(state, settings, now) : released(state, now);
      yield* Ref.set(trigger, next);
      if (action._tag === "Start") yield* start(action.mode, now);
      if (action._tag === "Stop") yield* stop(now);
    });

  yield* feedback.report({ _tag: "Ready" });
  yield* Stream.runForEach(keys.events, handle);
}).pipe(Effect.scoped);
