import assert from "node:assert/strict";
import { test } from "node:test";
import { compiledOnly, isCompiled, judgedByMoon } from "./compiled.mjs";

const never = () => assert.fail("the gate should not be asked about these files");
const projects = ["packages/core", "desktop", "tools/performance/perf"];

test("source, tests and manifests of core and perf are compiled", () => {
  for (const file of [
    "packages/core/src/llm.rs",
    "packages/core/src/prompts/cleanup.txt",
    "packages/core/tests/fixtures/jfk.wav",
    "packages/core/defaults.json",
    "packages/core/moon.yml",
    "tools/performance/perf/src/main.rs",
    "tools/performance/perf/tests/unit/main.rs",
    "tools/performance/perf/moon.yml",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
  ]) {
    assert.ok(isCompiled(file), file);
  }
});

test("files perf reads while it runs are not compiled", () => {
  for (const file of [
    "packages/core/data.json",
    "packages/core/README.md",
    "tools/performance/perf/scenarios.json",
    "tools/performance/perf/run.sh",
    "tools/performance/perf/perf_report.py",
    "scripts/fetch-test-fixtures.sh",
    ".github/workflows/ci.yml",
    "packages/core/src.rs",
    "Cargo.toml.orig",
  ]) {
    assert.ok(!isCompiled(file), file);
  }
});

test("only compiled files changed", () => {
  assert.equal(compiledOnly(["packages/core/src/llm.rs", "Cargo.lock"], never, projects), true);
});

test("nothing changed", () => {
  assert.equal(compiledOnly([], never, projects), false);
  assert.equal(compiledOnly(null, never, projects), false);
});

test("no compiled file changed", () => {
  assert.equal(compiledOnly(["tools/performance/perf/scenarios.json"], never, projects), false);
});

test("other files that do not affect the gate leave it compiled only", () => {
  const asked = [];
  const result = compiledOnly(["packages/core/src/llm.rs", "docs/testing.md", "desktop/src/main.rs"], (files) => {
    asked.push(...files);
    return false;
  }, projects);
  assert.equal(result, true);
  assert.deepEqual(asked, ["docs/testing.md", "desktop/src/main.rs"]);
});

test("another file that affects the gate means it is not compiled only", () => {
  const result = compiledOnly(["packages/core/src/llm.rs", "tools/performance/perf/run.sh"], () => true, projects);
  assert.equal(result, false);
});

test("Moon judges files inside a project and Markdown anywhere", () => {
  assert.ok(judgedByMoon("desktop/src/main.rs", projects));
  assert.ok(judgedByMoon("docs/testing.md", projects));
  assert.ok(judgedByMoon("README.md", projects));
  assert.ok(!judgedByMoon(".gitattributes", projects));
  assert.ok(!judgedByMoon("desktop-extra/a.rs", projects));
  assert.ok(!judgedByMoon("scripts/fetch-test-fixtures.sh", projects));
});

test("a file outside every project means it is not compiled only, without asking Moon", () => {
  assert.equal(compiledOnly(["packages/core/tests/unit/llm.rs", ".gitattributes"], never, projects), false);
});
