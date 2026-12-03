import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { browser } from "@wdio/globals";
import logger from "@wdio/logger";
import {
  chmodSync,
  closeSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  openSync,
  renameSync,
  rmSync,
} from "node:fs";
import { createServer } from "node:net";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "../../..");
const TARGET = process.env.CARGO_TARGET_DIR ?? path.join(ROOT, "target");
const EXE = process.platform === "win32" ? ".exe" : "";
const STARTUP_MS = 90_000;
const POLL_MS = 2_000;

export const OUTPUT = path.join(ROOT, ".build", "e2e");
export const FIXTURE = path.join(ROOT, "tests", "e2e", "fixtures", "library.json");
const BUILT = path.join(TARGET, "e2e", `speechify${EXE}`);
const APP = path.join(OUTPUT, "bin", `speechify${EXE}`);
const SEED = path.join(TARGET, "debug", `seed${EXE}`);

export function prepareApp(): void {
  for (const binary of [BUILT, SEED]) {
    if (!existsSync(binary)) {
      throw new Error(`${binary} is missing. Run \`npm run e2e\`, which builds it first.`);
    }
  }
  const unchecked = path.join(path.dirname(APP), `unchecked-${process.pid}${EXE}`);
  mkdirSync(path.dirname(APP), { recursive: true });
  copyFileSync(BUILT, unchecked);
  chmodSync(unchecked, 0o755);
  const version = execFileSync(unchecked, ["--version"], { encoding: "utf8" });
  if (!version.includes("(e2e)")) {
    rmSync(unchecked, { force: true });
    throw new Error(
      `${BUILT} is a normal build (${version.trim()}), which would open your real library. Run \`npm run e2e\` to build the test app.`,
    );
  }
  renameSync(unchecked, APP);
}

export function specName(specs: string[]): string {
  return path.basename(specs[0] ?? "spec").replace(/\.e2e\.ts$/, "");
}

export interface Running {
  name: string;
  dir: string;
  port: number;
  process: ChildProcess;
}

let running: Running | undefined;

function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      server.close(() =>
        typeof address === "object" && address ? resolve(address.port) : reject(address),
      );
    });
  });
}

function isolatedHomeEnvironment(dir: string): NodeJS.ProcessEnv {
  const sandboxHomePath = (name: string) => path.join(dir, "home", name);
  return {
    XDG_CONFIG_HOME: sandboxHomePath("config"),
    XDG_CACHE_HOME: sandboxHomePath("cache"),
    XDG_DATA_HOME: sandboxHomePath("data"),
  };
}

async function waitForWebDriver(
  port: number,
  child: ChildProcess,
  failure: () => Error | undefined,
) {
  const deadline = Date.now() + STARTUP_MS;
  while (Date.now() < deadline) {
    const failed = failure();
    if (failed) throw new Error(`Speechify could not start: ${failed.message}`);
    if (exited(child)) {
      throw new Error(
        `Speechify exited (${child.exitCode ?? child.signalCode}) before it was ready`,
      );
    }
    try {
      const response = await fetch(`http://127.0.0.1:${port}/status`, {
        signal: AbortSignal.timeout(POLL_MS),
      });
      const body = (await response.json()) as { value?: { ready?: boolean } };
      if (body.value?.ready) return;
    } catch {}
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  throw new Error(`Speechify did not answer WebDriver on port ${port} within ${STARTUP_MS} ms`);
}

async function start(name: string, dir: string, port: number): Promise<Running> {
  const log = openSync(path.join(dir, "app.log"), "a");
  const child = spawn(APP, [], {
    env: {
      ...process.env,
      ...isolatedHomeEnvironment(dir),
      SPEECHIFY_E2E_DATA_DIR: path.join(dir, "data"),
      TAURI_WEBDRIVER_PORT: String(port),
    },
    stdio: ["ignore", log, log],
  });
  closeSync(log);
  let failure: Error | undefined;
  child.once("error", (error) => (failure = error));
  const orphan = () => child.kill();
  process.once("exit", orphan);
  child.once("exit", () => process.off("exit", orphan));
  try {
    await waitForWebDriver(port, child, () => failure);
  } catch (error) {
    await stopProcess(child);
    throw error;
  }
  return { name, dir, port, process: child };
}

export async function launch(name: string): Promise<Running> {
  const dir = path.join(OUTPUT, "runs", name);
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  execFileSync(SEED, [path.join(dir, "data"), FIXTURE], { stdio: "inherit" });
  running = await start(name, dir, await freePort());
  return running;
}

function exited(child: ChildProcess): boolean {
  return child.exitCode !== null || child.signalCode !== null;
}

async function stopProcess(child: ChildProcess): Promise<void> {
  if (exited(child)) return;
  const exitEvent = new Promise((resolve) => child.once("exit", resolve));
  child.kill();
  await exitEvent;
}

export async function stop(): Promise<void> {
  if (!running) return;
  await stopProcess(running.process);
  running = undefined;
}

export async function restart(): Promise<void> {
  if (!running) throw new Error("Speechify is not running");
  const { name, dir, port } = running;
  await stopProcess(running.process);
  running = undefined;
  running = await start(name, dir, port);
  const quiet = (level: "silent" | "warn") =>
    ["webdriver", "webdriverio"].forEach((name) => logger.setLevel(name, level));
  quiet("silent");
  try {
    await browser.reloadSession();
  } finally {
    quiet("warn");
  }
}
