import {
  type Command,
  type Event,
  type Message,
  MessageLine,
  nothingRemembered,
  remember,
  snapshot,
} from "@speechify/core";
import { Effect, Ref, Schema, Semaphore } from "effect";

const encodeLine = Schema.encodeSync(MessageLine);

const send = (message: Message) =>
  Effect.sync(() => process.stdout.write(`${encodeLine(message)}\n`));

export const makeBridge = Effect.gen(function* () {
  const remembered = yield* Ref.make(nothingRemembered);
  const inOrder = yield* Semaphore.make(1);

  const report = (event: Event) =>
    Effect.gen(function* () {
      const { seq } = yield* Ref.updateAndGet(remembered, (state) => remember(state, event));
      yield* send({ _tag: "Numbered", seq, event });
    }).pipe(inOrder.withPermits(1));

  const handle = (command: Command) => {
    switch (command._tag) {
      case "Replay":
        return Ref.get(remembered).pipe(
          Effect.flatMap((state) => send(snapshot(state))),
          inOrder.withPermits(1),
        );
    }
  };

  return { report, handle };
});
