import { defineConfig, devices } from "@playwright/test"

const url = "http://127.0.0.1:5173"

export default defineConfig({
  testDir: "specs",
  globalSetup: "./harness/setup.ts",
  globalTeardown: "./harness/teardown.ts",
  fullyParallel: true,
  workers: process.env.CI ? 2 : 1,
  timeout: 120_000,
  expect: { timeout: 30_000 },
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? "github" : "list",
  use: { baseURL: url, trace: "retain-on-failure" },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: {
    command: "npm run dev --workspace @speechify/ui",
    cwd: "../..",
    url,
    reuseExistingServer: !process.env.CI
  }
})
