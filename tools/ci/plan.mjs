import { execFileSync } from "node:child_process";
import { appendFileSync, mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

const STEPS = {
  lint: ["lint", "test-report"],
  test: ["test", "build"],
  coverage: ["coverage"],
};
const TARGETS = [...Object.values(STEPS).flat(), "release", "measure"];
const env = process.env;
const moonBin = path.join(
  "node_modules",
  ".bin",
  process.platform === "win32" ? "moon.cmd" : "moon",
);

function moon(args, input) {
  const { SPEECHIFY_REQUIRE_NATIVE, ...rest } = env;
  const out = execFileSync(moonBin, args, {
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    shell: process.platform === "win32",
    stdio: [input === undefined ? "ignore" : "pipe", "pipe", "inherit"],
    input,
    env: { ...rest, MOON_COLOR: "false" },
  });
  return JSON.parse(out.slice(out.indexOf("{")));
}

function commitExists(sha) {
  if (!sha || /^0+$/.test(sha)) return false;
  try {
    execFileSync("git", ["cat-file", "-e", `${sha}^{commit}`], { stdio: "ignore" });
    return true;
  } catch {
    return false;
  }
}

function isAncestor(sha) {
  try {
    execFileSync("git", ["merge-base", "--is-ancestor", sha, "HEAD"], { stdio: "ignore" });
    return true;
  } catch {
    return false;
  }
}

function lastMeasured() {
  const gh = (args) =>
    execFileSync("gh", args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
  try {
    const found = gh([
      "api",
      "--paginate",
      `repos/${env.GITHUB_REPOSITORY}/releases?per_page=100`,
      "--jq",
      '.[] | select((.draft | not) and (.tag_name | test("-nightly[.]")) and any(.assets[]; .name == "performance.json")) | .tag_name',
    ]);
    const tag = found.split("\n")[0].trim();
    if (!tag) return null;
    const dir = mkdtempSync(path.join(tmpdir(), "baseline-"));
    gh(["release", "download", tag, "--repo", env.GITHUB_REPOSITORY, "--pattern", "performance.json", "--dir", dir]);
    const sha = JSON.parse(readFileSync(path.join(dir, "performance.json"), "utf8")).head_sha;
    return { tag, sha };
  } catch {
    return null;
  }
}

const taskName = (id) => id.slice(id.lastIndexOf(":") + 1);

function everyTask() {
  const { tasks } = moon(["query", "tasks"]);
  const ids = Object.entries(tasks).flatMap(([project, list]) =>
    Object.keys(list).map((task) => `${project}:${task}`),
  );
  return Object.fromEntries(
    ids.filter((id) => TARGETS.includes(taskName(id))).map((id) => [id, {}]),
  );
}

const GATE_PROJECT = "perf";
const GATE = [`${GATE_PROJECT}:release`, `${GATE_PROJECT}:measure`];
const DEPENDENCY_KINDS = ["dependencies", "dev-dependencies", "build-dependencies"];
const CARGO_FIELDS = ["package", "features", "bin", "dev-features", "target", ...DEPENDENCY_KINDS];

function gateDependencies() {
  const { projects } = moon(["query", "projects"]);
  const byId = new Map(projects.map((project) => [project.id, project]));
  const names = new Set();
  const seen = new Set();
  const pending = [GATE_PROJECT];
  while (pending.length) {
    const id = pending.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    const project = byId.get(id);
    const cargo = project?.config.project?.metadata?.metadata?.cargo;
    if (!cargo || Object.keys(cargo).some((field) => !CARGO_FIELDS.includes(field))) return null;
    const tables = DEPENDENCY_KINDS.map((kind) => cargo[kind] ?? {});
    for (const kinds of Object.values(cargo.target ?? {})) {
      if (Object.keys(kinds).some((kind) => !DEPENDENCY_KINDS.includes(kind))) return null;
      tables.push(...Object.values(kinds));
    }
    for (const table of tables) for (const name of Object.keys(table)) names.add(name);
    for (const dep of project.dependencies ?? []) pending.push(dep.id);
  }
  return names;
}

function workspacePins(rev) {
  let text;
  try {
    text = execFileSync("git", ["show", `${rev}:Cargo.toml`], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    });
  } catch {
    return null;
  }
  if (text.includes('"""') || text.includes("'''")) return null;
  const rest = [];
  const pins = new Map();
  let inPins = false;
  let found = 0;
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (line.startsWith("[")) {
      const header = line.replace(/#.*$/, "").replace(/\s+/g, "");
      if (header.startsWith("[workspace.dependencies.")) return null;
      inPins = header === "[workspace.dependencies]";
      if (inPins) found += 1;
      rest.push(raw);
      continue;
    }
    if (!inPins) {
      rest.push(raw);
      continue;
    }
    if (line === "" || line.startsWith("#")) continue;
    const entry = /^([A-Za-z0-9_-]+)\s*=\s*("[^"\\]*"|\{[^{}]*\})\s*(?:#.*)?$/.exec(line);
    if (!entry || pins.has(entry[1])) return null;
    pins.set(entry[1], entry[2]);
  }
  return found === 1 ? { rest: rest.join("\n"), pins } : null;
}

function changedFiles(base) {
  const files = new Set();
  for (const range of [[base, "HEAD"], [`${base}...HEAD`]]) {
    try {
      const out = execFileSync("git", ["diff", "--name-only", "--no-renames", "-z", ...range], {
        encoding: "utf8",
        maxBuffer: 64 * 1024 * 1024,
        stdio: ["ignore", "pipe", "ignore"],
      });
      for (const file of out.split("\0")) if (file) files.add(file);
    } catch {
      return null;
    }
  }
  return [...files];
}

function gatePinsOnly(base, tasks) {
  if (!GATE.some((id) => id in tasks)) return null;
  const files = changedFiles(base);
  if (!files?.includes("Cargo.toml")) return null;
  const others = files.filter((file) => file !== "Cargo.toml");
  if (others.length) {
    const query = ["query", "affected", "--downstream", "deep"];
    const { tasks: without = {} } = moon(query, JSON.stringify({ files: others }));
    if (GATE.some((id) => id in without)) return null;
  }
  const before = workspacePins(base);
  const after = workspacePins("HEAD");
  const used = before && after && gateDependencies();
  if (!used || before.rest !== after.rest) return null;
  const changed = [...new Set([...before.pins.keys(), ...after.pins.keys()])].filter(
    (name) => before.pins.get(name) !== after.pins.get(name),
  );
  return changed.some((name) => used.has(name)) ? null : changed.sort();
}

let gatePins = null;

function affectedTasks(base) {
  const { tasks = {} } = moon(["query", "affected", `${base}:HEAD`, "--downstream", "deep"]);
  const selected = Object.fromEntries(
    Object.entries(tasks).filter(([id]) => TARGETS.includes(taskName(id))),
  );
  gatePins = gatePinsOnly(base, selected);
  if (gatePins) for (const id of GATE) delete selected[id];
  return selected;
}

function skipped(fallback) {
  if (!gatePins) return fallback;
  if (!gatePins.length) {
    return "`Cargo.toml` changed only comments or spacing in `[workspace.dependencies]`";
  }
  const names = gatePins.map((name) => `\`${name}\``).join(", ");
  return `\`Cargo.toml\` changed only pins that \`${GATE_PROJECT}\` and its dependencies do not use: ${names}`;
}

function why(state) {
  const files = [...(state.files ?? [])].sort();
  const shown = files.slice(0, 3).map((f) => `\`${f}\``);
  if (files.length > 3) shown.push(`and ${files.length - 3} more`);
  for (const name of state.env ?? []) shown.push(`\`$${name}\` is set`);
  for (const id of state.upstream ?? []) shown.push(`\`${id}\` is affected`);
  if (!shown.length) shown.push(prBase ? "affected" : "everything");
  return shown.join(", ");
}

const event = env.EVENT_NAME;
const onMain = env.GIT_REF === "refs/heads/main";
const prBase = event === "pull_request" && commitExists(env.PR_BASE) ? env.PR_BASE : null;
const tasks = prBase ? affectedTasks(prBase) : everyTask();

let measure = false;
let measureWhy = "measured only on pull requests and on main";
if (prBase) {
  measure = "perf:measure" in tasks;
  measureWhy = measure ? why(tasks["perf:measure"]) : skipped("nothing it measures changed");
} else if (event === "pull_request") {
  measure = true;
  measureWhy = "the base commit is not in this clone";
} else if (onMain) {
  const last = lastMeasured();
  if (last && commitExists(last.sha) && isAncestor(last.sha)) {
    const since = affectedTasks(last.sha);
    measure = "perf:measure" in since;
    measureWhy = measure
      ? why(since["perf:measure"])
      : skipped(
          `nothing it measures changed since \`${last.sha.slice(0, 10)}\`, measured for ${last.tag}`,
        );
  } else {
    measure = true;
    measureWhy = last ? "the last measured commit is not an ancestor of this one" : "no earlier measurement to compare with";
  }
}

const ids = Object.keys(tasks).sort();
const outputs = {};
for (const [step, names] of Object.entries(STEPS)) {
  const selected = ids.filter((id) => names.includes(taskName(id)));
  outputs[step] = selected.length > 0;
  outputs[`${step}_tasks`] = selected.join(" ");
}
outputs.fixtures = "core:test" in tasks;
outputs.native = ids.some((id) => id.startsWith("desktop:"));
outputs.measure = measure;
for (const [key, value] of Object.entries(outputs)) {
  appendFileSync(env.GITHUB_OUTPUT ?? "/dev/stdout", `${key}=${value}\n`);
}

const rows = ids.map((id) => `| \`${id}\` | ${why(tasks[id])} |`);
const summary = [
  `### What this run checks`,
  ``,
  prBase
    ? `Tasks whose inputs changed since \`${prBase.slice(0, 10)}\`, found by \`moon query affected\`.`
    : event === "pull_request"
      ? `Every task: the base commit is not in this clone.`
      : `Every task: this is not a pull request.`,
  ``,
  `Performance gate: **${measure ? "runs" : "skipped"}** (${measureWhy}).`,
  ``,
  ...(rows.length ? [`| Task | Why |`, `| --- | --- |`, ...rows] : [`Nothing to run.`]),
  ``,
].join("\n");
if (env.GITHUB_STEP_SUMMARY) appendFileSync(env.GITHUB_STEP_SUMMARY, summary);
else console.log(summary);
