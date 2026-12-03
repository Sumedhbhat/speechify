import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";

const files = execFileSync("git", ["ls-files", "-z", "*.rs"], { encoding: "utf8" })
  .split("\0")
  .filter((file) => file.split("/").includes("src"));

function split(list) {
  const parts = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < list.length; i++) {
    if (list[i] === "(") depth++;
    else if (list[i] === ")") depth--;
    else if (list[i] === "," && depth === 0) {
      parts.push(list.slice(start, i).trim());
      start = i + 1;
    }
  }
  if (list.slice(start).trim()) parts.push(list.slice(start).trim());
  return parts;
}

function needsTest(predicate) {
  const call = predicate.match(/^(all|any|not)\s*\(([\s\S]*)\)$/);
  if (!call) return predicate === "test";
  const parts = split(call[2]);
  if (call[1] === "all") return parts.some(needsTest);
  if (call[1] === "any") return parts.length > 0 && parts.every(needsTest);
  return false;
}

const TEST = /^(\w+::)*test(\s*\([\s\S]*\))?$/;

function testOnly(attribute) {
  const body = attribute.replace(/^#!?\[\s*|\s*\]$/g, "");
  if (TEST.test(body)) return true;
  const cfg = body.match(/^cfg\s*\(([\s\S]*)\)$/);
  if (cfg) return needsTest(cfg[1].trim());
  const cfgAttr = body.match(/^cfg_attr\s*\(([\s\S]*)\)$/);
  if (cfgAttr) {
    const [predicate, ...applied] = split(cfgAttr[1]);
    return needsTest(predicate) || applied.some((part) => testOnly(`#[${part}]`));
  }
  return false;
}

function attributes(text) {
  const found = [];
  const pattern = /#!?\[/g;
  for (let match; (match = pattern.exec(text)); ) {
    let depth = 0;
    let end = match.index + 1;
    for (; end < text.length; end++) {
      if (text[end] === "[") depth++;
      else if (text[end] === "]" && --depth === 0) break;
    }
    found.push({ at: match.index, end: end + 1, text: text.slice(match.index, end + 1) });
  }
  return found;
}

const STUB = /^\s*#\[path = "([^"]+)"\]\s*(pub\(crate\) )?mod tests;/;

function stubIsAllowed(file, rest) {
  const stub = rest.match(STUB);
  if (!stub) return false;
  const parts = file.split("/");
  const crate = parts.slice(0, parts.lastIndexOf("src")).join("/");
  const target = path.posix.normalize(path.posix.join(path.posix.dirname(file), stub[1]));
  return target.startsWith(`${crate}/tests/unit/`) && target.endsWith(".rs");
}

const problems = [];
for (const file of files) {
  const text = readFileSync(file, "utf8");
  for (const attribute of attributes(text)) {
    if (!testOnly(attribute.text)) continue;
    const allowed = attribute.text === "#[cfg(test)]" && stubIsAllowed(file, text.slice(attribute.end));
    if (!allowed) {
      const line = text.slice(0, attribute.at).split("\n").length;
      problems.push(`${file}:${line}: ${attribute.text} in a source file`);
    }
  }
}

if (problems.length) {
  console.error(problems.join("\n"));
  console.error(
    "\nRust tests live in <crate>/tests/unit/, mirroring src/, and each source file names its tests with\n" +
      '#[cfg(test)]\n#[path = "<relative path>/tests/unit/<module>.rs"]\nmod tests;\nSee docs/testing.md.',
  );
  process.exit(1);
}
console.log(`${files.length} Rust source files keep their tests in tests/unit/.`);
