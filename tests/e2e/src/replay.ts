import {
  type Event,
  Feedback,
  type Key,
  type KeyEvent,
  Keys,
  Microphone,
  Paste,
} from "@speechify/core";
import { type Cause, Deferred, Effect, Layer, Queue, Stream } from "effect";
import { type Clip, samples } from "./clips.ts";

const chunkSamples = 2_560;
const shortestPress = "300 millis";

interface Playing {
  readonly audio: Float32Array;
  readonly played: Deferred.Deferred<void>;
}

const chunks = (audio: Float32Array) =>
  Array.from({ length: Math.ceil(audio.length / chunkSamples) }, (_, i) =>
    audio.subarray(i * chunkSamples, (i + 1) * chunkSamples),
  );

const recordingOf = ({ audio, played }: Playing, stopped: Deferred.Deferred<void>) =>
  Stream.fromIterable(chunks(audio)).pipe(
    Stream.concat(Stream.fromEffect(Deferred.succeed(played, undefined)).pipe(Stream.drain)),
    Stream.concat(Stream.fromEffect(Deferred.await(stopped)).pipe(Stream.drain)),
  );

export const makeReplay = Effect.gen(function* () {
  const keyEvents = yield* Queue.unbounded<KeyEvent, Cause.Done>();
  const nextAudio = yield* Queue.unbounded<Playing>();
  const events = yield* Queue.unbounded<Event>();
  const pastes = yield* Queue.unbounded<string>();

  const platform = Layer.mergeAll(
    Layer.succeed(Keys, { events: Stream.fromQueue(keyEvents) }),
    Layer.succeed(Microphone, {
      open: Effect.gen(function* () {
        const playing = yield* Queue.take(nextAudio);
        const stopped = yield* Deferred.make<void>();
        return {
          audio: recordingOf(playing, stopped),
          stop: Deferred.succeed(stopped, undefined).pipe(Effect.asVoid),
        };
      }),
    }),
    Layer.succeed(Paste, {
      paste: (text: string) => Queue.offer(pastes, text).pipe(Effect.asVoid),
    }),
    Layer.succeed(Feedback, {
      report: (event: Event) => Queue.offer(events, event).pipe(Effect.asVoid),
    }),
  );

  const key = (phase: KeyEvent["phase"], which: Key = "RightShift") =>
    Queue.offer(keyEvents, { key: which, phase });

  const hold = (audio: Float32Array) =>
    Effect.gen(function* () {
      const played = yield* Deferred.make<void>();
      yield* Queue.offer(nextAudio, { audio, played });
      yield* key("down");
      yield* Deferred.await(played);
      yield* Effect.sleep(shortestPress);
      const heard = yield* Queue.clear(events);
      yield* key("up");
      return heard;
    });

  const tap = Effect.gen(function* () {
    yield* Queue.offer(nextAudio, {
      audio: new Float32Array(),
      played: yield* Deferred.make<void>(),
    });
    yield* key("down");
    yield* key("up");
  });

  const handsFree = (clip: Clip, which: Key) =>
    Effect.gen(function* () {
      yield* Queue.offer(nextAudio, {
        audio: new Float32Array(),
        played: yield* Deferred.make<void>(),
      });
      yield* key("down", which);
      yield* key("up", which);
      const played = yield* Deferred.make<void>();
      yield* Queue.offer(nextAudio, { audio: samples(clip), played });
      yield* key("down", which);
      yield* key("up", which);
      yield* Deferred.await(played);
      yield* key("down", which);
      const pastedWhileHeld = yield* Queue.size(pastes);
      yield* Effect.sleep("200 millis");
      const stillNothing = (yield* Queue.size(pastes)) === pastedWhileHeld;
      yield* key("up", which);
      return stillNothing;
    });

  const nextEvent = Queue.take(events).pipe(
    Effect.flatMap((event) =>
      event._tag === "Failed" ? Effect.die(new Error(event.message)) : Effect.succeed(event),
    ),
  );

  const waitFor = <Tag extends Event["_tag"]>(tag: Tag) =>
    nextEvent.pipe(
      Effect.repeat({ until: (event) => event._tag === tag }),
      Effect.map((event) => event as Extract<Event, { _tag: Tag }>),
    );

  return {
    platform,
    say: (clip: Clip) => hold(samples(clip)),
    tap,
    handsFree,
    waitFor,
    nextPaste: Queue.take(pastes),
    pastesSoFar: Queue.clear(pastes),
  };
});
