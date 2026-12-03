import { browser } from "@wdio/globals";
import type { Options } from "@wdio/types";
import { SevereServiceError } from "webdriverio";
import { existsSync, rmSync } from "node:fs";
import { APP, OUTPUT, SEED, launch, restart, specName, stop } from "./support/app.ts";
import { ReplayService } from "./support/replay.ts";
import { writeReport } from "./support/report.ts";

declare global {
  namespace WebdriverIO {
    interface Browser {
      restartApp(): Promise<void>;
    }
  }
}

export const config: Options.Testrunner & { capabilities: WebdriverIO.Capabilities[] } = {
  runner: "local",
  specs: ["./specs/**/*.e2e.ts"],
  maxInstances: 1,
  hostname: "127.0.0.1",
  port: 4445,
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
    for (const binary of [APP, SEED]) {
      if (!existsSync(binary)) {
        throw new SevereServiceError(
          `${binary} is missing. Run \`npm run e2e\`, which builds it first.`,
        );
      }
    }
  },

  async beforeSession(config, _capabilities, specs) {
    config.port = (await launch(specName(specs))).port;
  },

  before() {
    browser.addCommand("restartApp", restart);
  },

  async afterSession() {
    await stop();
  },

  onComplete() {
    console.log(`\nReplay: ${writeReport()}\n`);
  },
};
