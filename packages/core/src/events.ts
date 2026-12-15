import { Schema } from "effect";
import { Entry, Settings } from "./library.ts";
import { Transcript } from "./transcript.ts";

export const Event = Schema.TaggedUnion({
  Downloading: { received: Schema.Number, total: Schema.Number },
  Loading: {},
  Ready: {},
  Heard: { text: Transcript },
  Finished: { text: Schema.String },
  Cancelled: {},
  Failed: { message: Schema.String },
  SettingsChanged: { settings: Settings },
});
export type Event = typeof Event.Type;

export const Command = Schema.TaggedUnion({
  Replay: { id: Schema.String },
  History: { id: Schema.String },
  SetSettings: { settings: Settings },
});
export type Command = typeof Command.Type;

export const Message = Schema.TaggedUnion({
  Numbered: { seq: Schema.Int, event: Event },
  Snapshot: { id: Schema.String, seq: Schema.Int, events: Schema.Array(Event) },
  History: { id: Schema.String, entries: Schema.Array(Entry) },
});
export type Message = typeof Message.Type;

export const MessageLine = Schema.fromJsonString(Message);
export const CommandLine = Schema.fromJsonString(Command);
