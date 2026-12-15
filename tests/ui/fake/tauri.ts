import type { Message } from "@speechify/core";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";

declare global {
  interface Window {
    speechifySnapshot: Message;
    speechifyHoldReplay?: boolean;
    speechifyReleaseReplay: () => void;
    speechifySay: (message: Message) => Promise<void>;
    speechifyExit: () => Promise<void>;
  }
}

const replayReleased = new Promise<void>((release) => {
  window.speechifyReleaseReplay = release;
});

const say = (message: Message) => emit("sidecar://line", JSON.stringify(message));

const answerReplay = async () => {
  if (window.speechifyHoldReplay) await replayReleased;
  await say(window.speechifySnapshot);
};

mockIPC(
  (command, args) => {
    if (command !== "send") throw new Error(`the fake Tauri has no command ${command}`);
    const { line } = args as { line: string };
    if (JSON.parse(line)._tag === "Replay") void answerReplay();
  },
  { shouldMockEvents: true },
);

window.speechifySay = say;
window.speechifyExit = () => emit("sidecar://exit", 1);
