import { build } from "esbuild";
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, realpathSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const desktop = fileURLToPath(new URL("..", import.meta.url));
const root = join(desktop, "..", "..");
const out = join(desktop, "sidecar");
const binaries = join(desktop, "binaries");
const nativePackages = {
  "transcribe-cpp": join(root, "packages", "transcribe-cpp"),
  "uiohook-napi": join(root, "packages", "os"),
};

interface Manifest {
  readonly dependencies?: Record<string, string>;
  readonly optionalDependencies?: Record<string, string>;
}

const packageDir = (name: string, from: string): string | undefined => {
  const candidate = join(from, "node_modules", name);
  if (existsSync(join(candidate, "package.json"))) return realpathSync(candidate);
  const parent = dirname(from);
  return parent === from ? undefined : packageDir(name, parent);
};

const copyWithDependencies = (name: string, from: string, copied: Set<string>) => {
  if (copied.has(name)) return;
  const dir = packageDir(name, from);
  if (!dir) return;
  copied.add(name);
  cpSync(dir, join(out, "node_modules", name), { recursive: true, dereference: true });
  const manifest: Manifest = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  const wanted = { ...manifest.optionalDependencies, ...manifest.dependencies };
  for (const dependency of Object.keys(wanted)) copyWithDependencies(dependency, dir, copied);
};

const hostTriple = () => {
  const info = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
  const host = info.split("\n").find((line) => line.startsWith("host: "));
  if (!host) throw new Error("rustc -vV printed no host triple");
  return host.slice("host: ".length);
};

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
await build({
  entryPoints: [join(root, "apps", "sidecar", "src", "main.ts")],
  outfile: join(out, "main.mjs"),
  bundle: true,
  platform: "node",
  format: "esm",
  target: "node24",
  external: Object.keys(nativePackages),
  banner: {
    js: "import { createRequire } from 'node:module'; const require = createRequire(import.meta.url);",
  },
  logLevel: "warning",
});
const copied = new Set<string>();
for (const name of nativePackages) copyWithDependencies(name, root, copied);

mkdirSync(binaries, { recursive: true });
const extension = process.platform === "win32" ? ".exe" : "";
const node = join(binaries, `speechify-node-${hostTriple()}${extension}`);
if (!existsSync(node)) cpSync(process.execPath, node);
console.error(
  `bundled the sidecar with ${[...copied].toSorted().join(", ")} and ${process.execPath}`,
);
