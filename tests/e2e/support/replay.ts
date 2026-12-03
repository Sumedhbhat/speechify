import { browser } from "@wdio/globals";
import type { Frameworks, Services } from "@wdio/types";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { OUTPUT, specName } from "./app.ts";

export const REPLAY = path.join(OUTPUT, "replay");
const ELEMENT = "element-6066-11e4-a23f-96fd06b5ab9";
const SLOW_MS = Number(process.env.E2E_SLOW_MS ?? 0);

export interface Frame {
  ms: number;
  action: string;
  target: string;
  ok: boolean;
  shot: string;
}

export interface TestRecord {
  title: string;
  state: "passed" | "failed";
  error: string;
  ms: number;
  frames: Frame[];
}

export interface SpecRecord {
  name: string;
  platform: string;
  log: string;
  tests: TestRecord[];
}

type Describe = (args: unknown[]) => string;

const ACTIONS: Record<string, Describe> = {
  elementClick: () => "Click",
  elementSendKeys: ([, text]) => `Type “${String(text)}”`,
  elementClear: () => "Clear",
  navigateTo: ([url]) => `Open ${String(url)}`,
  refresh: () => "Reload the page",
  performActions: () => "Press keys",
};

function elementId(value: unknown): string | undefined {
  if (value && typeof value === "object") {
    const record = value as Record<string, unknown>;
    const id = record.elementId ?? record[ELEMENT];
    if (typeof id === "string") return id;
  }
  return undefined;
}

export class ReplayService implements Services.ServiceInstance {
  private spec: SpecRecord = { name: "", platform: process.platform, log: "", tests: [] };
  private test: TestRecord | undefined;
  private started = 0;
  private selectors = new Map<string, string>();
  private capturing = false;

  private get dir(): string {
    return path.join(REPLAY, this.spec.name);
  }

  beforeSession(_config: unknown, _capabilities: unknown, specs: string[]): void {
    this.spec.name = specName(specs);
    this.spec.log = path.relative(this.dir, path.join(OUTPUT, "runs", this.spec.name, "app.log"));
    rmSync(this.dir, { recursive: true, force: true });
    mkdirSync(this.dir, { recursive: true });
  }

  beforeTest(test: Frameworks.Test): void {
    this.started = Date.now();
    this.test = { title: test.title, state: "passed", error: "", ms: 0, frames: [] };
    this.spec.tests.push(this.test);
  }

  async afterCommand(name: string, args: unknown[], result: unknown): Promise<void> {
    if (name === "$" || name === "$$") {
      for (const element of Array.isArray(result) ? result : [result]) {
        const id = elementId(element);
        if (id) this.selectors.set(id, String(args[0]));
      }
      return;
    }
    const describe = ACTIONS[name];
    if (!describe) return;
    const target = name.startsWith("element") ? (this.selectors.get(String(args[0])) ?? "") : "";
    await this.capture(describe(args), target, true);
  }

  async afterAssertion(
    params: Parameters<NonNullable<Services.HookFunctions["afterAssertion"]>>[0],
  ): Promise<void> {
    const expected =
      params.expectedValue === undefined ? "" : ` ${JSON.stringify(params.expectedValue)}`;
    await this.capture(`Expect ${params.matcherName}${expected}`, "", params.result.pass);
  }

  async afterTest(_test: Frameworks.Test, _context: unknown, result: Frameworks.TestResult) {
    if (!this.test) return;
    if (!result.passed) {
      this.test.state = "failed";
      this.test.error = String(result.error?.message ?? result.error ?? "failed");
      await this.capture("Where the test failed", "", false);
    }
    this.test.ms = Date.now() - this.started;
    this.test = undefined;
    this.save();
  }

  after(): void {
    this.save();
  }

  private async capture(action: string, target: string, ok: boolean): Promise<void> {
    if (!this.test || this.capturing) return;
    this.capturing = true;
    const frame: Frame = { ms: Date.now() - this.started, action, target, ok, shot: "" };
    this.test.frames.push(frame);
    try {
      const name = `${this.spec.tests.length}-${this.test.frames.length}.png`;
      writeFileSync(path.join(this.dir, name), await browser.takeScreenshot(), "base64");
      frame.shot = name;
    } catch {
    } finally {
      this.capturing = false;
    }
    if (SLOW_MS > 0) await new Promise((resolve) => setTimeout(resolve, SLOW_MS));
  }

  private save(): void {
    writeFileSync(path.join(this.dir, "replay.json"), JSON.stringify(this.spec, null, 2));
  }
}
