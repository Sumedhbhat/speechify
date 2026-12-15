import { CommandLine, type Entry, MessageLine, type Settings } from "@speechify/core";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Schema } from "effect";

const lineEvent = "sidecar://line";
const answerDeadlineMillis = 5_000;

const decodeLine = Schema.decodeUnknownOption(MessageLine);
const encodeLine = Schema.encodeSync(CommandLine);

export const loadHistory = async (): Promise<ReadonlyArray<Entry>> => {
  const id = crypto.randomUUID();
  const { promise: answered, resolve } = Promise.withResolvers<ReadonlyArray<Entry>>();
  const stop = await listen<string>(lineEvent, ({ payload }) => {
    const message = decodeLine(payload);
    if (message._tag === "Some" && message.value._tag === "History" && message.value.id === id) {
      resolve(message.value.entries);
    }
  });
  let timer: ReturnType<typeof setTimeout> | undefined;
  const deadline = new Promise<never>((_, reject) => {
    timer = setTimeout(
      () => reject(new Error("Speechify did not send the history.")),
      answerDeadlineMillis,
    );
  });
  try {
    await invoke("send", { line: encodeLine({ _tag: "History", id }) });
    return await Promise.race([answered, deadline]);
  } finally {
    clearTimeout(timer);
    stop();
  }
};

export const saveSettings = (settings: Settings) =>
  invoke<void>("send", { line: encodeLine({ _tag: "SetSettings", settings }) });
