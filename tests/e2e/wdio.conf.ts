import { browser } from "@wdio/globals";
import type { Options } from "@wdio/types";
import { SevereServiceError } from "webdriverio";
import { rmSync } from "node:fs";
import { OUTPUT, launch, prepareApp, restart, specName, stop } from "./support/app.ts";
import { ReplayService, recordStartFailure, startReplay } from "./support/replay.ts";
import { choose } from "./support/ui.ts";
import { writeReport } from "./support/report.ts";

declare global {
  namespace WebdriverIO {
    interface Browser {
      restartApp(): Promise<void>;
      choose(label: string, value: string): Promise<void>;
    }
  }
}

const NO_APP_YET = 1;

export const config: Options.Testrunner & { capabilities: WebdriverIO.Capabilities[] } = {
  runner: "local",
  specs: ["./specs/**/*.e2e.ts"],
  maxInstances: 1,
  hostname: "127.0.0.1",
  port: NO_APP_YET,
  capabilities: [
    {
      browserName: "speechify",
      "wdio:tauriServiceOptions": { windowLabel: "main" },
    } as WebdriverIO.Capabilities,
  ],
  logLevel: "warn",
  waitforTimeout: 10_000,
  connectionRetryCount: 0,
  framework: "mocha",
  mochaOpts: { ui: "bdd", timeout: 120_000 },
  reporters: ["spec"],
  services: [[ReplayService, {}]],
  displayServer: "xvfb",

  onPrepare() {
    rmSync(OUTPUT, { recursive: true, force: true });
    try {
      prepareApp();
    } catch (error) {
      const name = "preflight";
      startReplay(name);
      recordStartFailure(name, error);
      throw new SevereServiceError(error instanceof Error ? error.message : String(error));
    }
  },

  async beforeSession(config, _capabilities, specs) {
    const name = specName(specs);
    startReplay(name);
    try {
      config.port = (await launch(name)).port;
    } catch (error) {
      recordStartFailure(name, error);
      throw error;
    }
    recordStartFailure(
      name,
      "Speechify started, but WebDriver could not open a session. WebdriverIO's output above the replay link has its error, and the app log may say why.",
    );
  },

  before() {
    browser.addCommand("restartApp", restart);
    browser.addCommand("choose", choose);
  },

  async afterSession() {
    await stop();
  },

  onComplete() {
    console.log(`\nReplay: ${writeReport()}\n`);
  },
};
