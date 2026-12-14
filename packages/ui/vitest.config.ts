import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    environment: "jsdom",
    include: ["tests/**/*.test.ts"],
    setupFiles: ["tests/setup-dom.ts"],
    restoreMocks: true,
    coverage: {
      provider: "v8",
      include: ["src/**/*.ts"],
      exclude: ["src/main.ts", "src/bar.ts", "src/shared/api.ts", "src/env.d.ts"],
      reporter: ["text", "html"],
      reportsDirectory: "../../coverage/ui",
      thresholds: { lines: 85, functions: 85, branches: 85, statements: 85 },
    },
  },
});
