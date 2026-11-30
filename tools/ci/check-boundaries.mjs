import path from "node:path";
import {
  cargoPackages,
  desktopCoreCrates,
  desktopProblems,
  readTree,
  root,
  uiProblems,
} from "./architecture.mjs";

const parts = process.argv.slice(2);
const wanted = (part) => parts.length === 0 || parts.includes(part);
const problems = [];

if (wanted("desktop")) {
  const files = new Map();
  for (const [file, source] of readTree(path.join(root, "desktop", "src"), (name) =>
    name.endsWith(".rs"),
  )) {
    files.set(`desktop/src/${file}`, source);
  }
  for (const [file, source] of readTree(
    path.join(root, "desktop"),
    (name) => name === "build.rs",
  )) {
    if (!file.includes("/")) files.set(`desktop/${file}`, source);
  }
  problems.push(...desktopProblems(files, desktopCoreCrates(cargoPackages())));
}

if (wanted("ui")) {
  problems.push(...uiProblems(readTree(path.join(root, "ui", "src"), () => true)));
}

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`Module boundaries hold for ${parts.length ? parts.join(" and ") : "desktop and ui"}.`);
