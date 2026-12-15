import { type Command, CommandLine, type Event, type Message, MessageLine } from "@speechify/core";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Schema } from "effect";

const lineEvent = "sidecar://line";
const exitEvent = "sidecar://exit";

const decodeLine = Schema.decodeUnknownOption(MessageLine);
const encodeLine = Schema.encodeSync(CommandLine);

const send = (command: Command) => invoke<void>("send", { line: encodeLine(command) });

export interface Handlers {
  readonly onEvent: (event: Event) => void;
  readonly onExit: () => void;
  readonly onFailure: (message: string) => void;
}

const describe = (cause: unknown) => (cause instanceof Error ? cause.message : String(cause));

const merge = (onEvent: (event: Event) => void) => {
  let caughtUp = false;
  let after = 0;
  const early: Array<Message> = [];
  const apply = (message: Message) => {
    if (message._tag === "Snapshot") {
      message.events.forEach(onEvent);
      after = message.seq;
      caughtUp = true;
      early.forEach(apply);
    } else if (message.seq > after) onEvent(message.event);
  };
  return (message: Message) =>
    caughtUp || message._tag === "Snapshot" ? apply(message) : early.push(message);
};

export const connect = async ({ onEvent, onExit, onFailure }: Handlers) => {
  const receive = merge(onEvent);
  const stopLines = await listen<string>(lineEvent, ({ payload }) => {
    const message = decodeLine(payload);
    if (message._tag === "Some") receive(message.value);
  });
  const stopExit = await listen(exitEvent, onExit);
  const disconnect = () => {
    stopLines();
    stopExit();
  };
  try {
    await send({ _tag: "Replay" });
  } catch (cause) {
    disconnect();
    onFailure(`The window could not reach Speechify: ${describe(cause)}`);
  }
  return disconnect;
};
