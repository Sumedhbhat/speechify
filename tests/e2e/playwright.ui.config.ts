import { defineConfig } from "@playwright/test";
import { resolve } from "node:path";
import config from "./playwright.config.ts";

export default defineConfig(config, {
  outputDir: resolve(import.meta.dirname, "../../.build/e2e/ui-results"),
  reporter: "list",
});
