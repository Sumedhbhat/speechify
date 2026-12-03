"""Compare the shared Cargo inputs that can reach the performance binary."""

import json
import sys
import tomllib
from collections import defaultdict


def canonical(value):
    # Canonical JSON distinguishes boolean, integer and float values.
    return json.dumps(value, sort_keys=True, allow_nan=False)


def package_id(package):
    return package["name"], package["version"], package.get("source", "")


def locked_dependencies(text, crate):
    lock = tomllib.loads(text)
    if type(lock["version"]) is not int or lock["version"] != 4:
        raise ValueError("unsupported Cargo.lock format")

    packages = defaultdict(list)
    for package in lock["package"]:
        packages[package["name"]].append(package)

    def resolve(reference):
        # Cargo adds a version and source to disambiguate repeated package names.
        name, *qualifiers = reference.split(" ", 2)
        matches = packages[name]
        if qualifiers:
            matches = [package for package in matches if package["version"] == qualifiers[0]]
        if len(qualifiers) == 2:
            matches = [
                package for package in matches
                if f"({package.get('source', '')})" == qualifiers[1]
            ]
        (package,) = matches
        return package

    (root,) = [package for package in packages[crate] if "source" not in package]
    graph = {}
    pending = [root]
    while pending:
        package = pending.pop()
        identity = package_id(package)
        if identity in graph:
            continue
        dependencies = [resolve(ref) for ref in package.get("dependencies", [])]
        # Compare resolved edges so that an extra copy outside this graph is irrelevant.
        graph[identity] = {**package, "dependencies": sorted(map(package_id, dependencies))}
        pending.extend(dependencies)
    return canonical(sorted(graph.items()))


def unused_pins(manifests, locks, names, crate):
    before, after = map(tomllib.loads, manifests)
    before_pins = before["workspace"].pop("dependencies")
    after_pins = after["workspace"].pop("dependencies")
    if canonical(before) != canonical(after):
        return None

    changed = {
        name
        for name in before_pins.keys() | after_pins.keys()
        if canonical(before_pins.get(name)) != canonical(after_pins.get(name))
    }
    if changed.intersection(names):
        return None

    if locks:
        before_lock, after_lock = (locked_dependencies(lock, crate) for lock in locks)
        if before_lock != after_lock:
            return None
    return sorted(changed)


if __name__ == "__main__":
    try:
        result = unused_pins(**json.load(sys.stdin.buffer))
    except (KeyError, TypeError, ValueError) as error:
        print(f"Keeping the performance gate: {error}", file=sys.stderr)
        result = None
    print(json.dumps(result))
