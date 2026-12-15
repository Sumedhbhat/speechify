import { fileURLToPath } from "node:url";
import { build } from "vite";

export const fakeTauriScript = fileURLToPath(
  new URL("../test-results/fake-tauri.js", import.meta.url),
);

export default async () => {
  await build({
    configFile: false,
    logLevel: "warn",
    build: {
      lib: {
        entry: fileURLToPath(new URL("tauri.ts", import.meta.url)),
        formats: ["iife"],
        name: "fakeTauri",
      },
      outDir: fileURLToPath(new URL("../test-results", import.meta.url)),
      emptyOutDir: false,
      rollupOptions: { output: { entryFileNames: "fake-tauri.js" } },
    },
  });
};
