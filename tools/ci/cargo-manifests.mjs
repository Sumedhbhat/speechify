import { execFileSync } from "node:child_process";
import { readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { posix, resolve } from "node:path";

const root = resolve(import.meta.dirname, "../..");
const moon = createRequire(resolve(root, "package.json")).resolve("@moonrepo/cli/moon.js");
const projectQueryOutput = execFileSync(process.execPath, [moon, "query", "projects"], {
  cwd: root,
  encoding: "utf8",
  maxBuffer: 64 * 1024 * 1024,
  env: { ...process.env, MOON_COLOR: "false" },
});
const projects = JSON.parse(projectQueryOutput.slice(projectQueryOutput.indexOf("{"))).projects;
const cargoMetadata = (project) => project.config.project?.metadata?.metadata?.cargo;
const crates = new Map(
  projects.filter((project) => project.language === "rust").map((project) => {
    if (!cargoMetadata(project)?.package?.name) {
      throw new Error(`${project.id}: set project.metadata.cargo.package.name in moon.yml`);
    }
    return [project.id, project];
  }),
);
const KINDS = { production: "dependencies", development: "dev-dependencies", build: "build-dependencies" };

const key = (name) => (/^[A-Za-z0-9_-]+$/.test(name) ? name : JSON.stringify(name));
const value = (v) =>
  Array.isArray(v)
    ? `[${v.map(value).join(", ")}]`
    : v !== null && typeof v === "object"
      ? `{ ${Object.entries(v).map(([k, x]) => `${key(k)} = ${value(x)}`).join(", ")} }`
      : JSON.stringify(v);
const table = (header, entries) =>
  `[${header}]\n${Object.entries(entries).map(([k, v]) => `${key(k)} = ${value(v)}\n`).join("")}`;

function manifest(project) {
  const { package: packageMetadata, "dev-features": devFeatures = {}, target = {}, bin = [], test = [], ...rest } = cargoMetadata(project);
  const external = (deps = {}) =>
    Object.fromEntries(
      Object.entries(deps).map(([name, dep]) => {
        const extra = Object.keys(dep ?? {}).filter((field) => !["features", "optional"].includes(field));
        if (extra.length) {
          throw new Error(`${project.id}: ${name} sets ${extra.join(", ")}; set it in [workspace.dependencies] in the root Cargo.toml`);
        }
        return [name, { workspace: true, ...dep }];
      }),
    );
  const local = (id) => {
    const dep = crates.get(id);
    return [cargoMetadata(dep).package.name, { path: posix.relative(project.source, dep.source) }];
  };
  const edges = Object.fromEntries(Object.values(KINDS).map((kind) => [kind, {}]));
  for (const dep of project.dependencies ?? []) {
    if (!crates.has(dep.id)) continue;
    if (!KINDS[dep.scope]) throw new Error(`${project.id}: unsupported Cargo scope ${dep.scope} for ${dep.id}`);
    const [crate, path] = local(dep.id);
    edges[KINDS[dep.scope]][crate] = path;
  }
  for (const [id, features] of Object.entries(devFeatures)) {
    const self = id === project.id;
    if (!crates.has(id) || !(self || (project.dependencies ?? []).some((dep) => dep.id === id))) {
      throw new Error(`${project.id}: dev-features names ${id}, which is neither this crate nor a Cargo crate in dependsOn`);
    }
    const [crate, path] = self ? [cargoMetadata(project).package.name, { path: "." }] : local(id);
    edges["dev-dependencies"][crate] = { ...path, features };
  }

  const { name, description, ...more } = packageMetadata;
  const inherited = { version: { workspace: true }, edition: { workspace: true }, license: { workspace: true } };
  const overrides = Object.keys(inherited).filter((field) => Object.hasOwn(more, field));
  if (overrides.length) {
    throw new Error(`${project.id}: package sets ${overrides.join(", ")}; set it in [workspace.package] in the root Cargo.toml`);
  }
  const parts = [table("package", { name, ...(description ? { description } : {}), ...inherited, ...more })];
  for (const kind of ["build-dependencies", "dependencies", "dev-dependencies"]) {
    const all = { ...edges[kind], ...external(rest[kind]) };
    if (Object.keys(all).length) parts.push(table(kind, all));
  }
  for (const [section, entries] of Object.entries(rest)) {
    if (!Object.values(KINDS).includes(section)) parts.push(table(key(section), entries));
  }
  for (const [targetSelector, kinds] of Object.entries(target)) {
    for (const [kind, deps] of Object.entries(kinds)) {
      if (!Object.values(KINDS).includes(kind)) throw new Error(`${project.id}: unknown target table ${kind}`);
      parts.push(table(`target.${key(targetSelector)}.${kind}`, external(deps)));
    }
  }
  for (const entry of bin) parts.push(table("bin", entry).replace("[bin]", "[[bin]]"));
  for (const entry of test) parts.push(table("test", entry).replace("[test]", "[[test]]"));
  return `# Generated from moon.yml by \`npm run sync:cargo\`. Edit moon.yml instead.\n\n${parts.join("\n")}`;
}

const manifests = [...crates.values()].map((project) => [resolve(root, project.source, "Cargo.toml"), manifest(project)]);
for (const [file, text] of manifests) {
  const current = (() => {
    try {
      return readFileSync(file, "utf8");
    } catch {
      return null;
    }
  })();
  if (current === text) continue;
  const temporaryManifest = `${file}.${process.pid}.tmp`;
  writeFileSync(temporaryManifest, text);
  try {
    renameSync(temporaryManifest, file);
  } catch (error) {
    rmSync(temporaryManifest, { force: true });
    if (readFileSync(file, "utf8") !== text) throw error;
  }
}
console.log(`Generated Cargo.toml for ${crates.size} crates from moon.yml.`);
