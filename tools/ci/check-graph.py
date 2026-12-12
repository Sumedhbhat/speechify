"""Check Cargo workspace inheritance and Moon's inferred Rust project dependencies."""

import json
from pathlib import Path
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]


def query(*command):
    output = subprocess.check_output(command, cwd=ROOT, text=True)
    return json.loads(output[output.index("{"):])


def check_inheritance(manifest, problems):
    with manifest.open("rb") as file:
        data = tomllib.load(file)
    source = manifest.relative_to(ROOT)
    for field in ("version", "edition", "license"):
        if data["package"].get(field) != {"workspace": True}:
            problems.append(f"{source}: inherit package.{field} from the workspace")
    for section in [data, *data.get("target", {}).values()]:
        for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
            for name, spec in section.get(kind, {}).items():
                if isinstance(spec, dict) and (spec.get("workspace") or "path" in spec):
                    continue
                problems.append(f"{source}: inherit {name} from [workspace.dependencies]")


def main():
    projects = query("node", "node_modules/@moonrepo/cli/moon.js", "query", "projects")["projects"]
    by_dir = {ROOT / p["source"]: p for p in projects}
    packages = query("cargo", "metadata", "--no-deps", "--format-version", "1", "--offline")["packages"]
    rust_ids = {p["id"] for p in projects if p["language"] == "rust"}
    members = set()
    problems = []
    for package in packages:
        manifest = Path(package["manifest_path"])
        check_inheritance(manifest, problems)
        project = by_dir.get(manifest.parent)
        if not project:
            problems.append(f"{manifest}: missing project in .moon/workspace.yml")
            continue
        members.add(project["id"])
        expected = set()
        inferred = {d["id"]: d for d in project.get("dependencies", [])}
        for dep in package["dependencies"]:
            if not dep.get("path") or Path(dep["path"]) == manifest.parent:
                continue
            target = by_dir.get(Path(dep["path"]))
            if not target:
                problems.append(f"{manifest}: no Moon project for {dep['path']}")
                continue
            expected.add(target["id"])
            edge = inferred.get(target["id"])
            if not edge or edge["source"] != "implicit":
                problems.append(f"{manifest}: Moon must infer {dep['name']} from a direct path")
            elif dep["kind"] is None and edge["scope"] != "production":
                problems.append(f"{manifest}: Moon classified {dep['name']} as {edge['scope']} instead of production")
        for extra in sorted((inferred.keys() & rust_ids) - expected):
            problems.append(f"{manifest}: Moon lists {extra} but Cargo does not")
    for project in sorted(rust_ids - members):
        problems.append(f"{project}: missing Cargo workspace member")
    if problems:
        sys.exit("\n".join(problems))
    print(f"Moon's project graph matches Cargo for {len(packages)} crates.")


if __name__ == "__main__":
    main()
