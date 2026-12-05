import { defineConfig } from "@playwright/test";
import { resolve } from "node:path";

const root = resolve(import.meta.dirname, "../..");
const coverage = process.env.SPEECHIFY_E2E_COVERAGE === "1";
// Playwright 1.65 uses this flag to include Istanbul counters in traces.
const coverageTrace = { mode: "on", _coverage: true } as const;

export default defineConfig({
  testDir: "./specs",
  testMatch: "**/*.e2e.ts",
  fullyParallel: true,
  workers: 4,
  projects: [
    { name: "chromium" },
    {
      name: "slow",
      default: false,
      workers: 1,
      timeout: 120_000,
      use: { launchOptions: { slowMo: 300 } },
    },
  ],
  outputDir: resolve(root, ".build/e2e/results"),
  reporter: process.argv.includes("--list")
    ? "list"
    : [
        ["list"],
        ["html", { outputFolder: resolve(root, ".build/e2e/report"), open: "never" }],
        ...(coverage
          ? [["coverage", { outputDir: resolve(root, ".build/e2e/coverage-data") }] as const]
          : []),
      ],
  use: { trace: coverage ? coverageTrace : "on" },
  webServer: {
    command:
      "cargo build -p speechify-e2e --locked && node node_modules/vite/bin/vite.js --config tests/e2e/vite.config.ts",
    cwd: root,
    wait: { stdout: /http:\/\/127\.0\.0\.1:(?<speechify_test_port>\d+)\// },
    timeout: 300_000,
  },
});
