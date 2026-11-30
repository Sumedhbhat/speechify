import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, before, describe, test } from "node:test";
import {
  cargoPackages,
  desktopCoreCrates,
  desktopProblems,
  graphProblems,
  moonBin,
  moonProjects,
  readTree,
  root,
  run,
  uiProblems,
} from "./architecture.mjs";

const clone = (value) => JSON.parse(JSON.stringify(value));
const expectProblem = (problems, pattern) =>
  assert.ok(
    problems.some((problem) => pattern.test(problem)),
    `expected a problem matching ${pattern}, got:\n${problems.join("\n") || "(none)"}`,
  );

describe("workspace graph", () => {
  let projects;
  let packages;
  before(() => {
    projects = moonProjects();
    packages = cargoPackages();
  });
  const crate = (list, dir) =>
    list.find(
      (pkg) => path.relative(root, path.dirname(pkg.manifest_path)).split("\\").join("/") === dir,
    );
  const project = (list, id) => list.find((p) => p.id === id);
  const pathDep = (dir, extra = {}) => ({
    name: `speechify-${dir}`,
    path: path.join(root, dir),
    kind: null,
    rename: null,
    ...extra,
  });

  test("the real graph keeps to the allowed edges", () => {
    assert.deepEqual(graphProblems(projects, packages), []);
  });

  test("rejects core reaching up through a renamed Cargo dependency", () => {
    const changed = clone(packages);
    crate(changed, "core").dependencies.push(
      pathDep("application", { name: "speechify-application", rename: "engine" }),
    );
    const problems = graphProblems(projects, changed);
    expectProblem(problems, /core may not depend on application \(as engine\)/);
    expectProblem(problems, /core\/moon\.yml: add "application" to dependsOn/);
  });

  test("rejects application reaching the platform, even as a dev-dependency", () => {
    const changedCargo = clone(packages);
    crate(changedCargo, "application").dependencies.push(pathDep("os", { kind: "dev" }));
    const changedMoon = clone(projects);
    project(changedMoon, "application").dependencies.push({ id: "os" });
    const problems = graphProblems(changedMoon, changedCargo);
    expectProblem(problems, /application\/Cargo\.toml: application may not depend on os/);
    expectProblem(problems, /application\/moon\.yml: application may not depend on os/);
  });

  test("rejects a workspace crate pulled in from a registry instead of its path", () => {
    const changed = clone(packages);
    crate(changed, "perf").dependencies.push({
      name: "speechify-application",
      path: null,
      rename: null,
    });
    expectProblem(graphProblems(projects, changed), /must be a path dependency/);
  });

  test("rejects dependencies between UI and OS", () => {
    const changed = clone(projects);
    (project(changed, "ui").dependencies ??= []).push({ id: "os" });
    (project(changed, "os").dependencies ??= []).push({ id: "ui" });
    const problems = graphProblems(changed, packages);
    expectProblem(problems, /ui may not depend on os/);
    expectProblem(problems, /os may not depend on ui/);
  });

  test("rejects a Cargo package or dependency at the UI bundling edge", () => {
    const changed = clone(packages);
    crate(changed, "desktop").dependencies.push(pathDep("ui", { rename: "frontend" }));
    expectProblem(graphProblems(projects, changed), /frontend points at ui.*bundling/);
    changed.push({
      name: "speechify-ui",
      manifest_path: path.join(root, "ui", "Cargo.toml"),
      dependencies: [],
    });
    expectProblem(graphProblems(projects, changed), /ui may not define a Cargo package/);
  });

  test("rejects a project whose layer or tags drift", () => {
    const changed = clone(projects);
    project(changed, "application").config.tags = ["layer/application", "scope/desktop"];
    project(changed, "perf").layer = "library";
    const problems = graphProblems(changed, packages);
    expectProblem(problems, /application\/moon\.yml: tags must be/);
    expectProblem(problems, /perf\/moon\.yml: layer must be "tool"/);
  });

  test("rejects a project missing from the architecture table", () => {
    const changed = clone(projects);
    changed.push({
      id: "util",
      source: "util",
      layer: "library",
      config: { tags: [] },
      dependencies: [],
    });
    expectProblem(graphProblems(changed, packages), /util: not in the architecture table/);
  });
});

describe("Moon's native constraints with the real configuration", () => {
  let scratch;
  const moon = () => {
    try {
      run(moonBin(), ["query", "projects"], { cwd: scratch, stdio: ["ignore", "pipe", "pipe"] });
      return "";
    } catch (error) {
      return `${error.stdout}${error.stderr}`;
    }
  };
  const withEdge = (source, target, check) => {
    const file = path.join(scratch, source, "moon.yml");
    const original = readFileSync(file, "utf8");
    const config = original.match(/^dependsOn: (.*)$/m);
    const deps = config ? JSON.parse(config[1]) : [];
    const changed = `dependsOn: ${JSON.stringify([...deps, target])}`;
    writeFileSync(
      file,
      config
        ? original.replace(config[0], changed)
        : original.replace(/^(tags: .*)$/m, `$1\n${changed}`),
    );
    try {
      check(moon());
    } finally {
      writeFileSync(file, original);
    }
  };

  before(() => {
    scratch = mkdtempSync(path.join(tmpdir(), "speechify-moon-"));
    mkdirSync(path.join(scratch, ".moon"));
    cpSync(path.join(root, ".moon", "workspace.yml"), path.join(scratch, ".moon", "workspace.yml"));
    cpSync(path.join(root, ".moon", "tasks"), path.join(scratch, ".moon", "tasks"), {
      recursive: true,
    });
    for (const project of moonProjects()) {
      mkdirSync(path.join(scratch, project.source), { recursive: true });
      cpSync(
        path.join(root, project.source, "moon.yml"),
        path.join(scratch, project.source, "moon.yml"),
      );
    }
  });
  after(() => rmSync(scratch, { recursive: true, force: true }));

  test("accepts the real graph", () => {
    assert.equal(moon(), "");
  });

  for (const [source, target, reason] of [
    ["application", "os", /invalid_tag_relationship/],
    ["core", "os", /invalid_tag_relationship/],
    ["bench", "application", /invalid_tag_relationship/],
    ["os", "perf", /invalid_layer_relationship/],
  ]) {
    test(`rejects ${source} -> ${target}`, () =>
      withEdge(source, target, (output) => assert.match(output, reason)));
  }
});

describe("desktop source boundary", () => {
  let files;
  let crates;
  before(() => {
    files = new Map();
    for (const [file, source] of readTree(path.join(root, "desktop", "src"), (name) =>
      name.endsWith(".rs"),
    )) {
      files.set(`desktop/src/${file}`, source);
    }
    crates = desktopCoreCrates(cargoPackages());
  });
  const changed = (file, edit) => {
    const copy = new Map(files);
    copy.set(file, edit(copy.get(file) ?? ""));
    return desktopProblems(copy, crates);
  };
  const command = "desktop/src/commands.rs";

  test("the real desktop reaches the engine only from its wiring modules", () => {
    assert.deepEqual(desktopProblems(files, crates), []);
    assert.match(files.get("desktop/src/models.rs"), /speechify_core::/);
    assert.match(files.get("desktop/src/startup.rs"), /speechify_core::/);
  });

  test("rejects a command module importing the engine", () => {
    expectProblem(
      changed(command, (source) => `use speechify_core::store::Store;\n${source}`),
      /desktop\/src\/commands\.rs:1: the speech engine is used only from/,
    );
  });

  test("rejects fully qualified and absolute engine paths", () => {
    const body = (source) =>
      source.replace(
        "pub fn models(shared: App) -> Vec<SpeechModel> {",
        "pub fn models(shared: App) -> Vec<SpeechModel> {\n    let _ = ::speechify_core::catalog::models();\n    let _ = speechify_core::catalog::dictation();",
      );
    const problems = changed(command, body);
    assert.equal(problems.filter((problem) => problem.startsWith(`${command}:`)).length, 2);
  });

  test("rejects the engine under a Cargo alias", () => {
    const packages = cargoPackages();
    packages
      .find((pkg) => pkg.name === "speechify")
      .dependencies.push({
        name: "speechify-core",
        path: path.join(root, "core"),
        rename: "engine",
      });
    const copy = new Map(files);
    copy.set(
      "desktop/src/shell.rs",
      `${files.get("desktop/src/shell.rs")}\nfn f() { engine::catalog::models(); }\n`,
    );
    expectProblem(
      desktopProblems(copy, desktopCoreCrates(packages)),
      /desktop\/src\/shell\.rs:\d+: the speech engine/,
    );
    assert.deepEqual(desktopProblems(copy, crates), []);
  });

  test("ignores the engine's name in comments and strings", () => {
    const quiet = (source) =>
      `// speechify_core::store\n/* speechify_core */\nconst NOTE: &str = "speechify_core::x";\nconst RAW: &str = r#"speechify_core"#;\nconst Q: char = '"';\n${source}`;
    assert.deepEqual(changed(command, quiet), []);
  });

  test("rejects a wiring module that re-exports the engine or serves commands", () => {
    expectProblem(
      changed(
        "desktop/src/models.rs",
        (source) => `pub use speechify_core::store::Store;\n${source}`,
      ),
      /models\.rs:1: wiring modules may not re-export/,
    );
    expectProblem(
      changed(
        "desktop/src/startup.rs",
        (source) => `pub(crate) type Engine = speechify_core::store::Store;\n${source}`,
      ),
      /startup\.rs:1: wiring modules may not re-export/,
    );
    expectProblem(
      changed(
        "desktop/src/startup.rs",
        (source) => `pub extern crate speechify_core as engine;\n${source}`,
      ),
      /startup\.rs:1: wiring modules may not re-export/,
    );
    expectProblem(
      changed(
        "desktop/src/platform.rs",
        (source) => `${source}\n#[tauri::command]\npub fn sneak() {}\n`,
      ),
      /platform\.rs:\d+: Tauri commands belong outside the wiring modules/,
    );
  });

  test("rejects #[path] and include! detours, and a missing wiring module", () => {
    expectProblem(
      changed("desktop/src/main.rs", (s) => `#[path = "models.rs"]\nmod again;\n${s}`),
      /#\[path\]/,
    );
    expectProblem(
      changed(command, (s) => `${s}\ninclude!("startup.rs");\n`),
      /include!/,
    );
    const copy = new Map(files);
    copy.delete("desktop/src/platform.rs");
    expectProblem(
      desktopProblems(copy, crates),
      /platform\.rs: listed as a wiring module but missing/,
    );
  });

  test("applies desktop rules to conditional Rust attributes", () => {
    expectProblem(
      changed(
        "desktop/src/main.rs",
        (source) => `${source}\n#[cfg_attr(all(), path = "models.rs")] mod again;\n`,
      ),
      /main\.rs:\d+: #\[path\] may not move modules/,
    );
    expectProblem(
      changed(
        "desktop/src/main.rs",
        (source) =>
          `${source}\n#[cfg_attr(all(), cfg_attr(all(), r#path = "models.rs"))] mod again;\n`,
      ),
      /main\.rs:\d+: #\[path\] may not move modules/,
    );
    expectProblem(
      changed(
        "desktop/src/startup.rs",
        (source) =>
          `${source}\n#[cfg_attr(all(), cfg_attr(all(), ::tauri::command))] fn command() {}\n`,
      ),
      /startup\.rs:\d+: Tauri commands belong outside the wiring modules/,
    );
    assert.deepEqual(
      changed(
        "desktop/src/startup.rs",
        (source) => `${source}\n#[cfg_attr(unix, allow(dead_code))] fn helper() {}\n`,
      ),
      [],
    );
  });

  test("balances conditional attribute arguments and ignores the predicate", () => {
    expectProblem(
      changed(
        "desktop/src/main.rs",
        (source) =>
          `${source}\n#[cfg_attr(all(), doc = stringify!([help]), path = "models.rs")] mod again;\n`,
      ),
      /main\.rs:\d+: #\[path\] may not move modules/,
    );
    expectProblem(
      changed(
        "desktop/src/startup.rs",
        (source) =>
          `${source}\n#[cfg_attr(all(), cfg_attr(all(), doc = stringify!({[help]}), tauri::command))] fn command() {}\n`,
      ),
      /startup\.rs:\d+: Tauri commands belong outside the wiring modules/,
    );
    assert.deepEqual(
      changed(
        "desktop/src/startup.rs",
        (source) =>
          `${source}\n#[cfg_attr(any(unix, path = "desktop"), allow(dead_code))] fn helper() {}\n`,
      ),
      [],
    );
  });
});

describe("ui source boundary", () => {
  let files;
  before(() => {
    files = readTree(path.join(root, "ui", "src"), () => true);
  });
  const changed = (file, edit) => {
    const copy = new Map(files);
    copy.set(file, edit(copy.get(file) ?? ""));
    return uiProblems(copy);
  };

  test("the real interface keeps shell -> pages -> features -> shared", () => {
    assert.deepEqual(uiProblems(files), []);
    assert.match(files.get("pages/home.ts"), /from "\.\.\/features\/history"/);
  });

  for (const [name, line, pattern] of [
    [
      "a runtime import",
      `import { createHomePage } from "../pages/home";`,
      /shared modules may not import page modules/,
    ],
    [
      "a type-only import",
      `import type { Page } from "../pages/home";`,
      /shared modules may not import page modules/,
    ],
    ["a re-export", `export * from "../pages/home";`, /shared modules may not import page modules/],
    [
      "a re-export with a string name",
      `export { createHomePage as "home-page" } from "../pages/home";`,
      /shared modules may not import page modules/,
    ],
    [
      "a type re-export",
      `export type { Dictation } from "../features/history/timing";`,
      /may not import feature history/,
    ],
    [
      "an inline type import",
      `type Home = typeof import("../pages/home");`,
      /shared modules may not import page modules/,
    ],
    [
      "a dynamic import with a template path",
      "export const home = import(`../pages/home`);",
      /shared modules may not import page modules/,
    ],
    [
      "a Vite root-relative import",
      `import "/src/pages/home.ts";`,
      /shared modules may not import page modules/,
    ],
    [
      "a root-relative worker import with a dot segment and query",
      `import HomeWorker from "/./src/pages/home.ts?worker";`,
      /shared modules may not import page modules/,
    ],
    [
      "a feature entry",
      `import { createHistory } from "../features/history";`,
      /may not import feature history/,
    ],
    [
      "the shell",
      `import { createApp } from "../app";`,
      /shared modules may not import shell modules/,
    ],
  ]) {
    test(`rejects ${name} from shared up the stack`, () => {
      expectProblem(
        changed("shared/format.ts", (source) => `${line}\n${source}`),
        new RegExp(`ui/src/shared/format\\.ts:1: .*${pattern.source}`),
      );
    });
  }

  test("checks imports inside JavaScript shims that TypeScript can load", () => {
    const copy = new Map(files);
    copy.set("shared/format.ts", `import "./shim";\n${files.get("shared/format.ts")}`);
    copy.set("shared/shim.js", `import "./ui";`);
    assert.deepEqual(uiProblems(copy), []);
    copy.set("shared/shim.js", `import "../pages/home";`);
    expectProblem(uiProblems(copy), /shared\/shim\.js:1: shared modules may not import page/);
  });

  test("checks type-only re-exports in MTS modules", () => {
    expectProblem(
      changed("shared/shim.mts", () => `export type { Page } from "../pages/home";`),
      /shared\/shim\.mts:1: shared modules may not import page/,
    );
  });

  test("checks Vite Worker and SharedWorker entry points", () => {
    for (const worker of ["Worker", "SharedWorker"]) {
      expectProblem(
        changed(
          "shared/worker-probe.ts",
          () => `new ${worker}(new URL("../pages/home.ts", import.meta.url), { type: "module" });`,
        ),
        /shared\/worker-probe\.ts:1: shared modules may not import page modules/,
      );
    }
    assert.deepEqual(
      changed(
        "shared/worker-probe.ts",
        () => 'new Worker(new URL("ui.ts", import.meta.url), { type: "module" });',
      ),
      [],
    );
    assert.deepEqual(
      changed(
        "shared/worker-probe.ts",
        () => 'new Worker(new URL("example.js", "https://example.com"));',
      ),
      [],
    );
  });

  test("checks root-relative directory indexes and paths that leave UI source", () => {
    const copy = new Map(files);
    copy.set("index.ts", `export const marker = "shell";`);
    for (const spec of ["/src", "/src/", "/src/.?worker"]) {
      copy.set("shared/path-probe.ts", `import "${spec}";`);
      expectProblem(
        uiProblems(copy),
        /shared\/path-probe\.ts:1: shared modules may not import shell/,
      );
    }
    for (const spec of ["/src/../outside.ts?worker", "../../outside.ts", "/outside.ts"]) {
      copy.set("shared/path-probe.ts", `import "${spec}";`);
      expectProblem(uiProblems(copy), /shared\/path-probe\.ts:1: .* resolves outside ui\/src/);
    }
    copy.delete("shared/path-probe.ts");
    copy.set("path-probe.ts", `import "/src/.";`);
    assert.deepEqual(uiProblems(copy), []);
  });

  test("rejects a feature importing a page or another feature", () => {
    expectProblem(
      changed(
        "features/history/timing.ts",
        (s) => `import type { Page } from "../../shared/deps";\nimport "../../pages/home";\n${s}`,
      ),
      /features\/history\/timing\.ts:2: feature modules may not import page modules/,
    );
    expectProblem(
      changed("features/history/index.ts", (s) => `import { createBar } from "../bar";\n${s}`),
      /feature modules may not import feature bar/,
    );
  });

  test("rejects a page reaching into a feature's internals or another page", () => {
    expectProblem(
      changed(
        "pages/home.ts",
        (s) => `import { seconds } from "../features/history/timing";\n${s}`,
      ),
      /use feature history through features\/history\/index\.ts/,
    );
    expectProblem(
      changed("pages/home.ts", (s) => `import { createNotesPage } from "./notes";\n${s}`),
      /page modules may not import page modules/,
    );
  });

  test("keeps Tauri behind the typed api", () => {
    expectProblem(
      changed("pages/notes.ts", (s) => `import { invoke } from "@tauri-apps/api/core";\n${s}`),
      /only shared\/api\.ts talks to Tauri/,
    );
  });

  test("ignores imports in comments and strings and rejects unresolved imports", () => {
    assert.deepEqual(
      changed(
        "shared/format.ts",
        (s) =>
          '// import "../pages/home";\n/* export * from "../app"; */\n' +
          'export const example = `import "../pages/home";`;\n' +
          s,
      ),
      [],
    );
    expectProblem(
      changed("shared/format.ts", (s) => `import "./missing";\n${s}`),
      /does not resolve/,
    );
    expectProblem(
      changed("widgets/thing.ts", () => `export const x = 1;\n`),
      /widgets\/thing\.ts: put it in ui\/src itself/,
    );
  });

  test("requires dynamic imports to have a determinable target", () => {
    expectProblem(
      changed(
        "shared/format.ts",
        (s) => "export const page = (name: string) => import(`../pages/${name}.ts`);\n" + s,
      ),
      /shared\/format\.ts:1: use a literal module path/,
    );
    expectProblem(
      changed(
        "shared/format.ts",
        (s) => 'export const pages = import.meta.glob("../pages/*.ts");\n' + s,
      ),
      /shared\/format\.ts:1: use explicit imports/,
    );
    assert.deepEqual(
      changed(
        "pages/notes.ts",
        (s) => "export const loadHistory = () => import(`../features/history`);\n" + s,
      ),
      [],
    );
  });

  test("allows the legitimate directions", () => {
    assert.deepEqual(
      changed(
        "pages/notes.ts",
        (s) =>
          `import type { HistoryOptions } from "../features/history";\nimport { h } from "../shared/ui";\n${s}`,
      ),
      [],
    );
    assert.deepEqual(
      changed(
        "features/bar/index.ts",
        (s) => `import { formatNumber } from "../../shared/format";\n${s}`,
      ),
      [],
    );
    assert.deepEqual(
      changed("app.ts", (s) => `import { createHistory } from "./features/history";\n${s}`),
      [],
    );
    expectProblem(
      changed("app.ts", (s) => `import { seconds } from "./features/history/timing";\n${s}`),
      /app\.ts:1: use feature history through features\/history\/index\.ts/,
    );
  });
});
