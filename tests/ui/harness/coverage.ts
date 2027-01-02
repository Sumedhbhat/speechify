import { type CoverageReportOptions, MCR } from "monocart-coverage-reports"
import { fileURLToPath } from "node:url"

export const collecting = process.env.SPEECHIFY_COVERAGE === "1"

const minimumLines = 85

const options: CoverageReportOptions = {
  name: "Speechify window",
  outputDir: fileURLToPath(new URL("../../../coverage/ui", import.meta.url)),
  reports: ["console-summary", "lcovonly", "html"],
  entryFilter: (entry) => entry.url.includes("/src/") && !/\.css(\?|$)/.test(entry.url),
  sourceFilter: (path) => !path.includes("bindings/") && !path.includes("node_modules")
}

export const coverage = () => MCR(options)

export const startCoverage = () => {
  if (collecting) coverage().cleanCache()
}

export const checkCoverage = async () => {
  if (!collecting) return
  const results = await coverage().generate()
  const lines = results?.summary.lines.pct
  if (typeof lines !== "number" || lines < minimumLines) {
    throw new Error(`the window's line coverage is ${String(lines)}%, below ${minimumLines}%`)
  }
}
