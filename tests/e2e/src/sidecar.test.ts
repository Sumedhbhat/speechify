import { type Message, MessageLine } from "@speechify/core";
import { Schema } from "effect";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const program = fileURLToPath(new URL("../../../apps/sidecar/src/main.ts", import.meta.url));
const decodeLine = Schema.decodeUnknownSync(MessageLine);
const exitDeadlineMillis = 10_000;

const startSidecar = () => {
  const { DISPLAY: _display, WAYLAND_DISPLAY: _wayland, ...env } = process.env;
  const models = mkdtempSync(join(tmpdir(), "speechify-sidecar-"));
  return spawn(process.execPath, [program], {
    env: { ...env, SPEECHIFY_MODELS: models },
    stdio: ["pipe", "pipe", "ignore"],
  });
};

const exited = (sidecar: ReturnType<typeof startSidecar>) =>
  new Promise<void>((resolve, reject) => {
    const deadline = setTimeout(
      () => reject(new Error("the sidecar did not exit")),
      exitDeadlineMillis,
    );
    sidecar.once("exit", () => {
      clearTimeout(deadline);
      resolve();
    });
  });

test(
  "the sidecar speaks only protocol on stdout and exits when the window goes away",
  {
    skip: process.platform !== "linux" && "needs a Linux machine without a display",
  },
  async () => {
    const sidecar = startSidecar();
    const messages: Array<Message> = [];
    const lines = createInterface({ input: sidecar.stdout });
    sidecar.stdin.write(`${JSON.stringify({ _tag: "Replay", id: "test" })}\n`);
    for await (const line of lines) {
      const message = decodeLine(line);
      messages.push(message);
      if (message._tag === "Snapshot") break;
    }
    const snapshot = messages.at(-1);
    assert.equal(snapshot?._tag, "Snapshot");
    assert.equal(snapshot._tag === "Snapshot" && snapshot.id, "test");
    assert.ok(
      messages.some((message) => message._tag === "Numbered" && message.event._tag === "Failed"),
      "without a display the sidecar reports that it cannot read keys",
    );
    const exit = exited(sidecar);
    sidecar.stdin.end();
    await exit;
  },
);
