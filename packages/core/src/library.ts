import { Context, type Effect, Schema } from "effect";
import type { PlatformError } from "./errors.ts";

export const Settings = Schema.Struct({ cleanup: Schema.Boolean, bar: Schema.Boolean });
export type Settings = typeof Settings.Type;

export const defaultSettings: Settings = { cleanup: true, bar: true };

export const Entry = Schema.Struct({ text: Schema.String, at: Schema.Number, words: Schema.Int });
export type Entry = typeof Entry.Type;

export const entryFor = (text: string, at: number): Entry => ({
  text,
  at,
  words: text.split(/\s+/).filter((word) => word !== "").length,
});

export class Library extends Context.Service<
  Library,
  {
    readonly settings: Effect.Effect<Settings>;
    readonly setSettings: (settings: Settings) => Effect.Effect<void, PlatformError>;
    readonly record: (text: string) => Effect.Effect<Entry, PlatformError>;
    readonly history: (newest: number) => Effect.Effect<ReadonlyArray<Entry>, PlatformError>;
  }
>()("@speechify/core/Library") {}
