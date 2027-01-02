import { fileURLToPath } from "node:url"
import { build } from "vite"
import { startCoverage } from "./coverage.ts"

export const transportScript = fileURLToPath(new URL("../.fake/transport.js", import.meta.url))

export default async () => {
  startCoverage()
  await build({
    configFile: false,
    logLevel: "warn",
    build: {
      lib: { entry: fileURLToPath(new URL("transport.ts", import.meta.url)), formats: ["iife"], name: "transport" },
      outDir: fileURLToPath(new URL("../.fake", import.meta.url)),
      emptyOutDir: false,
      rollupOptions: { output: { entryFileNames: "transport.js" } }
    }
  })
}
