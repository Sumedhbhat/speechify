import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { REPLAY, type SpecRecord } from "./replay.ts";

const PAGE = path.join(import.meta.dirname, "replay.html");
const SLOT = /(<script id="replay-data" type="application\/json">)[\s\S]*?(<\/script>)/;

export function writeReport(): string {
  const specs: SpecRecord[] = existsSync(REPLAY)
    ? readdirSync(REPLAY, { withFileTypes: true })
        .filter((entry) => entry.isDirectory())
        .map((entry) => path.join(REPLAY, entry.name, "replay.json"))
        .filter((file) => existsSync(file))
        .map((file) => JSON.parse(readFileSync(file, "utf8")) as SpecRecord)
    : [];
  const data = JSON.stringify(specs).replace(/</g, "\\u003c");
  const template = readFileSync(PAGE, "utf8");
  if (!SLOT.test(template)) throw new Error(`${PAGE} has no replay-data script`);
  const page = template.replace(SLOT, (_, open: string, close: string) => open + data + close);
  const reportPath = path.join(REPLAY, "index.html");
  writeFileSync(reportPath, page);
  return reportPath;
}
