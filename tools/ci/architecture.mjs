import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { parseSync, Visitor } from "vite";

export const root = path.resolve(import.meta.dirname, "../..");

export const PROJECTS = {
  desktop: {
    layer: "application",
    tags: ["layer/host", "scope/desktop"],
    allowed: ["application", "core", "os", "ui"],
  },
  ui: { layer: "library", tags: ["layer/presentation", "scope/desktop"], allowed: [] },
  application: {
    layer: "library",
    tags: ["layer/application", "scope/product"],
    allowed: ["core"],
  },
  os: { layer: "library", tags: ["layer/platform", "scope/desktop"], allowed: [] },
  core: { layer: "library", tags: ["layer/engine", "scope/speech"], allowed: ["foundation"] },
  foundation: {
    layer: "library",
    tags: ["layer/foundation", "scope/shared"],
    allowed: [],
    optional: true,
  },
  bench: { layer: "tool", tags: ["layer/tooling", "scope/quality"], allowed: ["core"] },
  perf: { layer: "tool", tags: ["layer/tooling", "scope/quality"], allowed: ["core"] },
};

export const DESKTOP_WIRING = [
  "desktop/src/startup.rs",
  "desktop/src/models.rs",
  "desktop/src/platform.rs",
];

const posix = (file) => file.split("\\").join("/");

export function run(bin, args, options = {}) {
  return execFileSync(bin, args, {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    shell: process.platform === "win32",
    ...options,
  });
}

export function moonBin() {
  return path.join(
    root,
    "node_modules",
    ".bin",
    process.platform === "win32" ? "moon.cmd" : "moon",
  );
}

export function moonProjects(cwd = root) {
  const out = run(moonBin(), ["query", "projects"], {
    cwd,
    env: { ...process.env, MOON_COLOR: "false" },
  });
  return JSON.parse(out.slice(out.indexOf("{"))).projects;
}

export function cargoPackages() {
  return JSON.parse(run("cargo", ["metadata", "--no-deps", "--format-version", "1", "--offline"]))
    .packages;
}

export function graphProblems(projects, packages, base = root) {
  const problems = [];
  const byId = new Map(projects.map((project) => [project.id, project]));
  const bySource = new Map(projects.map((project) => [posix(project.source), project]));
  const dirOf = (file) => posix(path.relative(base, file));
  const crates = new Map(packages.map((pkg) => [dirOf(path.dirname(pkg.manifest_path)), pkg]));
  const crateNames = new Set(packages.map((pkg) => pkg.name));
  const crateProjects = new Set(
    [...crates.keys()].map((dir) => bySource.get(dir)?.id).filter((id) => id && id !== "ui"),
  );

  for (const [id, policy] of Object.entries(PROJECTS)) {
    if (!policy.optional && !byId.has(id)) problems.push(`${id}: missing from .moon/workspace.yml`);
  }
  for (const project of projects) {
    const policy = PROJECTS[project.id];
    if (!policy) {
      problems.push(`${project.id}: not in the architecture table in tools/ci/architecture.mjs`);
      continue;
    }
    const where = `${project.source}/moon.yml`;
    if (project.layer !== policy.layer) {
      problems.push(`${where}: layer must be "${policy.layer}", not "${project.layer}"`);
    }
    const tags = [...(project.config?.tags ?? [])].sort();
    if (tags.join(",") !== [...policy.tags].sort().join(",")) {
      problems.push(
        `${where}: tags must be ${JSON.stringify(policy.tags)}, not ${JSON.stringify(tags)}`,
      );
    }
    for (const dep of project.dependencies ?? []) {
      if (!policy.allowed.includes(dep.id)) {
        problems.push(`${where}: ${project.id} may not depend on ${dep.id}`);
      }
    }
  }

  for (const [dir, pkg] of crates) {
    const project = bySource.get(dir);
    if (!project) {
      problems.push(`${dir}/Cargo.toml has no moon.yml listed in .moon/workspace.yml`);
      continue;
    }
    if (project.id === "ui") {
      problems.push(`${dir}/Cargo.toml: ui may not define a Cargo package`);
      continue;
    }
    const cargo = new Set();
    for (const dep of pkg.dependencies) {
      if (!dep.path) {
        if (crateNames.has(dep.name)) {
          problems.push(
            `${dir}/Cargo.toml: ${dep.name} is a workspace crate, so it must be a path dependency`,
          );
        }
        continue;
      }
      const target = bySource.get(dirOf(dep.path));
      if (!target) {
        problems.push(
          `${dir}/Cargo.toml: ${dep.rename ?? dep.name} points at ${dirOf(dep.path)}, which is not a moon project`,
        );
        continue;
      }
      if (target.id === "ui") {
        problems.push(
          `${dir}/Cargo.toml: ${dep.rename ?? dep.name} points at ui; the desktop-to-ui edge is for bundling`,
        );
        continue;
      }
      cargo.add(target.id);
      if (!(PROJECTS[project.id]?.allowed ?? []).includes(target.id)) {
        problems.push(
          `${dir}/Cargo.toml: ${project.id} may not depend on ${target.id} (as ${dep.rename ?? dep.name})`,
        );
      }
    }
    const declared = new Set(
      (project.dependencies ?? []).map((dep) => dep.id).filter((id) => crateProjects.has(id)),
    );
    for (const id of cargo) {
      if (!declared.has(id))
        problems.push(`${dir}/moon.yml: add "${id}" to dependsOn (Cargo.toml uses it)`);
    }
    for (const id of declared) {
      if (!cargo.has(id))
        problems.push(`${dir}/moon.yml: "${id}" is in dependsOn but not in Cargo.toml`);
    }
  }
  return [...new Set(problems)];
}

function blank(text) {
  return text.replace(/[^\n]/g, " ");
}

export function stripRust(source) {
  let out = "";
  let i = 0;
  const at = (offset) => source[i + offset];
  while (i < source.length) {
    if (at(0) === "/" && at(1) === "/") {
      const end = source.indexOf("\n", i);
      i = end < 0 ? source.length : end;
      continue;
    }
    if (at(0) === "/" && at(1) === "*") {
      const start = i;
      let depth = 0;
      do {
        if (at(0) === "/" && at(1) === "*") {
          depth++;
          i += 2;
        } else if (at(0) === "*" && at(1) === "/") {
          depth--;
          i += 2;
        } else {
          i++;
        }
      } while (depth > 0 && i < source.length);
      out += blank(source.slice(start, i));
      continue;
    }
    const raw = /^b?r(#*)"/.exec(source.slice(i, i + 260));
    if (raw && !/\w/.test(source[i - 1] ?? "")) {
      const close = `"${raw[1]}`;
      const end = source.indexOf(close, i + raw[0].length);
      const stop = end < 0 ? source.length : end + close.length;
      out += blank(source.slice(i, stop));
      i = stop;
      continue;
    }
    if (at(0) === '"') {
      const start = i++;
      while (i < source.length && source[i] !== '"') i += source[i] === "\\" ? 2 : 1;
      i++;
      out += blank(source.slice(start, i));
      continue;
    }
    if (at(0) === "'") {
      const char = /^'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]{1,6}\}|.)|[^\\'\n])'/.exec(
        source.slice(i, i + 12),
      );
      if (char) {
        out += blank(char[0]);
        i += char[0].length;
        continue;
      }
    }
    out += source[i++];
  }
  return out;
}

const lineOf = (text, index) => text.slice(0, index).split("\n").length;

function* rustAttributeItems(code, start, skipPredicate = false) {
  let depth = 0;
  let itemStart = start;
  for (let index = start; index < code.length; index++) {
    const token = code[index];
    if ("([{".includes(token)) {
      depth++;
      continue;
    }
    const closes = ")]}".includes(token);
    if (closes && depth > 0) {
      depth--;
      continue;
    }
    if (depth > 0 || (!closes && token !== ",")) continue;

    if (skipPredicate) {
      skipPredicate = false;
    } else {
      const item = code.slice(itemStart, index).trimStart();
      const offset = index - item.length;
      const conditional = /^(?:r#)?cfg_attr\s*\(/.exec(item);
      if (conditional) yield* rustAttributeItems(code, offset + conditional[0].length, true);
      else yield { item, offset };
    }
    if (closes) return;
    itemStart = index + 1;
  }
}

function* rustAttributes(code) {
  for (const match of code.matchAll(/#\s*\[/g)) {
    yield* rustAttributeItems(code, match.index + match[0].length);
  }
}

export function desktopProblems(files, coreCrates, wiring = DESKTOP_WIRING) {
  const problems = [];
  for (const file of wiring) {
    if (!files.has(file)) problems.push(`${file}: listed as a wiring module but missing`);
  }
  const names = coreCrates.map((name) => name.replace(/[^\w]/g, "")).filter(Boolean);
  const core = names.length ? new RegExp(`\\b(?:${names.join("|")})\\b`, "g") : null;
  for (const [file, source] of files) {
    const code = stripRust(source);
    const isWiring = wiring.includes(file);
    const report = (offset, message) =>
      problems.push(`${file}:${lineOf(code, offset)}: ${message}`);
    const found = (pattern, message) => {
      for (const match of code.matchAll(pattern)) report(match.index, message);
    };
    for (const { item, offset } of rustAttributes(code)) {
      if (/^(?:r#)?path\s*=/.test(item)) {
        report(offset, "#[path] may not move modules between the boundary's files");
      }
      if (isWiring && /^(?:::\s*)?(?:r#)?tauri\s*::\s*(?:r#)?command\b/.test(item)) {
        report(offset, "Tauri commands belong outside the wiring modules");
      }
    }
    found(/\binclude\s*!/g, "include! may not pull code past the boundary");
    if (isWiring) {
      found(
        /\bpub\s*(?:\([^)]*\)\s*)?(?:use|type|extern\s+crate)\b/g,
        "wiring modules may not re-export (pub use, pub type or pub extern crate)",
      );
    } else if (core) {
      found(
        core,
        `the speech engine is used only from ${wiring.join(", ")}; call speechify-application instead`,
      );
    }
  }
  return problems;
}

const isImportMeta = (node) => node?.type === "MetaProperty" && node.meta.name === "import";

function uiReferences(file, source) {
  const { program, comments, errors } = parseSync(file, source);
  const references = [];
  const problems = errors.map((error) => ({
    line: lineOf(source, error.labels[0]?.start ?? 0),
    message: error.message,
  }));
  if (problems.length) return { references, problems };
  const add = (node, target, resolveFromImporter = false) => {
    const line = lineOf(source, node.start);
    if (target?.type === "Literal" && typeof target.value === "string") {
      references.push({ spec: target.value, line, resolveFromImporter });
    } else if (target?.type === "TemplateLiteral" && target.expressions.length === 0) {
      references.push({ spec: target.quasis[0].value.cooked, line, resolveFromImporter });
    } else {
      problems.push({
        line,
        message: "use a literal module path so the UI boundary can be checked",
      });
    }
  };
  for (const comment of comments) {
    const reference = /^\/\s*<reference\s+path\s*=\s*(["'])([^"']+)\1/.exec(comment.value);
    if (comment.type === "Line" && reference) {
      references.push({ spec: reference[2], line: lineOf(source, comment.start) });
    }
  }
  new Visitor({
    ImportDeclaration: (node) => add(node, node.source),
    ExportAllDeclaration: (node) => add(node, node.source),
    ExportNamedDeclaration: (node) => {
      if (node.source) add(node, node.source);
    },
    ImportExpression: (node) => add(node, node.source),
    TSImportType: (node) => add(node, node.source),
    TSExternalModuleReference: (node) => add(node, node.expression),
    NewExpression(node) {
      const [url] = node.arguments;
      if (
        node.callee.type !== "Identifier" ||
        !["Worker", "SharedWorker"].includes(node.callee.name) ||
        url?.type !== "NewExpression" ||
        url.callee.type !== "Identifier" ||
        url.callee.name !== "URL"
      )
        return;
      const [target, base] = url.arguments;
      if (
        base?.type === "MemberExpression" &&
        !base.computed &&
        isImportMeta(base.object) &&
        base.property.name === "url"
      ) {
        add(node, target, true);
      }
    },
    CallExpression(node) {
      const { callee } = node;
      if (callee.type === "Identifier" && callee.name === "require") {
        add(node, node.arguments[0]);
      }
      if (
        callee.type === "MemberExpression" &&
        isImportMeta(callee.object) &&
        (callee.property.name === "glob" || callee.property.value === "glob")
      ) {
        problems.push({
          line: lineOf(source, node.start),
          message:
            "use explicit imports so the UI boundary can be checked instead of import.meta.glob",
        });
      }
    },
  }).visit(program);
  return { references, problems };
}

function kindOf(file) {
  const parts = file.split("/");
  if (parts.length === 1) return { kind: "shell" };
  if (parts[0] === "shared") return { kind: "shared" };
  if (parts[0] === "pages" && parts.length === 2) return { kind: "page" };
  if (parts[0] === "features" && parts.length >= 3) {
    return {
      kind: "feature",
      name: parts[1],
      entry: parts.length === 3 && parts[2] === "index.ts",
    };
  }
  return { kind: "unknown" };
}

const moduleExtensions = [".mjs", ".js", ".mts", ".ts", ".jsx", ".tsx", ".json"];

function resolveUiPath(base, files) {
  const tsFile = base.replace(/\.([cm]?)js(x?)$/, ".$1ts$2");
  const candidates = [base, tsFile];
  if (base.endsWith(".js")) candidates.push(`${base.slice(0, -3)}.tsx`);
  const index = path.posix.join(base, "index");
  candidates.push(
    ...moduleExtensions.map((ext) => `${base}${ext}`),
    ...moduleExtensions.map((ext) => `${index}${ext}`),
  );
  return candidates.find((candidate) => files.has(candidate));
}

export function uiProblems(files, src = "ui/src") {
  const problems = [];
  for (const [file, source] of files) {
    if (!/\.(?:[cm]?[jt]s|[jt]sx)$/.test(file)) continue;
    const from = kindOf(file);
    const where = (line) => `${src}/${file}:${line}`;
    if (from.kind === "unknown") {
      problems.push(
        `${src}/${file}: put it in ${src} itself (shell), pages/, features/<name>/ or shared/`,
      );
      continue;
    }
    const parsed = uiReferences(file, source);
    for (const { line, message } of parsed.problems) problems.push(`${where(line)}: ${message}`);
    for (const { spec, line, resolveFromImporter } of parsed.references) {
      const pathname = spec.split(/[?#]/, 1)[0];
      if (!resolveFromImporter && !pathname.startsWith(".") && !pathname.startsWith("/")) {
        if (spec.startsWith("@tauri-apps/") && file !== "shared/api.ts") {
          problems.push(
            `${where(line)}: only shared/api.ts talks to Tauri; use the typed api instead of ${spec}`,
          );
        }
        continue;
      }
      const modulePath = path.posix.resolve("/src", path.posix.dirname(file), pathname);
      if (modulePath !== "/src" && !modulePath.startsWith("/src/")) {
        problems.push(`${where(line)}: ${spec} resolves outside ${src}`);
        continue;
      }
      const target = resolveUiPath(modulePath.slice("/src/".length), files);
      if (!target) {
        problems.push(`${where(line)}: ${spec} does not resolve to a file in ${src}`);
        continue;
      }
      const to = kindOf(target);
      const above = from.kind === "shell" || from.kind === "page";
      const allowed =
        to.kind === "shared" ||
        (from.kind === "feature" && to.kind === "feature" && to.name === from.name) ||
        (above && to.kind === "feature" && to.entry) ||
        (from.kind === "shell" && (to.kind === "page" || to.kind === "shell"));
      if (!allowed) {
        const reason =
          above && to.kind === "feature"
            ? `use feature ${to.name} through features/${to.name}/index.ts`
            : `${from.kind} modules may not import ${to.kind === "feature" ? `feature ${to.name}` : `${to.kind} modules`}`;
        problems.push(`${where(line)}: ${reason} (${spec})`);
      }
    }
  }
  return problems;
}

export function readTree(dir, keep) {
  const files = new Map();
  const walk = (current) => {
    for (const name of readdirSync(current)) {
      const full = path.join(current, name);
      if (statSync(full).isDirectory()) walk(full);
      else if (keep(name)) files.set(posix(path.relative(dir, full)), readFileSync(full, "utf8"));
    }
  };
  if (existsSync(dir)) walk(dir);
  return files;
}

export function desktopCoreCrates(packages, base = root) {
  const core = posix(path.join(base, "core"));
  const desktop = packages.find(
    (pkg) => posix(path.dirname(pkg.manifest_path)) === posix(path.join(base, "desktop")),
  );
  const aliases = (desktop?.dependencies ?? [])
    .filter((dep) => dep.path && posix(dep.path) === core)
    .map((dep) => (dep.rename ?? dep.name).replaceAll("-", "_"));
  return [...new Set(["speechify_core", ...aliases])];
}
