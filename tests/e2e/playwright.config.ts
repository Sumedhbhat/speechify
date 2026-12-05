import { defineConfig } from "@playwright/test";
import { resolve } from "node:path";

const root = resolve(import.meta.dirname, "../..");

export default defineConfig({
  testDir: "./specs",
  testMatch: "**/*.e2e.ts",
  fullyParallel: true,
  workers: 4,
  outputDir: resolve(root, ".build/e2e/results"),
  reporter: process.argv.includes("--list")
    ? "list"
    : [["list"], ["html", { outputFolder: resolve(root, ".build/e2e/report"), open: "never" }]],
  use: { trace: "on" },
  webServer: {
    command:
      "cargo build -p speechify-e2e --locked && node node_modules/vite/bin/vite.js --config tests/e2e/vite.config.ts",
    cwd: root,
    wait: { stdout: /http:\/\/127\.0\.0\.1:(?<speechify_test_port>\d+)\// },
    timeout: 300_000,
  },
});
