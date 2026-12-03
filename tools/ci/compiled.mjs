export const COMPILED = [
  "packages/core/src/",
  "packages/core/tests/",
  "packages/core/defaults.json",
  "packages/core/moon.yml",
  "tools/performance/perf/src/",
  "tools/performance/perf/tests/",
  "tools/performance/perf/moon.yml",
  "Cargo.toml",
  "Cargo.lock",
  "rust-toolchain.toml",
];

export function isCompiled(file) {
  return COMPILED.some((entry) => (entry.endsWith("/") ? file.startsWith(entry) : file === entry));
}

export function compiledOnly(files, gateAffectedBy) {
  if (!files?.length) return false;
  const others = files.filter((file) => !isCompiled(file));
  if (others.length === files.length) return false;
  return !others.length || !gateAffectedBy(others);
}
