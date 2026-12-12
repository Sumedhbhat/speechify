#!/usr/bin/env python3
import datetime
import json
import sys


def order(version: str) -> tuple:
    core, _, pre = version.partition("-")
    numbers = tuple(int(part) for part in core.split("."))
    if not pre:
        return numbers, (1,)
    parts = tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in pre.split("."))
    return numbers, (0, parts)


def main() -> None:
    version, signature_file, url, notes_url = sys.argv[1:5]
    if len(sys.argv) > 5:
        try:
            with open(sys.argv[5], encoding="utf-8") as f:
                current = json.load(f)["version"]
        except (OSError, ValueError, KeyError):
            current = None
        if current and order(current) >= order(version):
            print(f"The feed already offers {current}; not replacing it with {version}.", file=sys.stderr)
            sys.exit(3)
    with open(signature_file, encoding="utf-8") as f:
        signature = f.read().strip()
    feed = {
        "version": version,
        "notes": f"Release notes: {notes_url}",
        "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": {"darwin-aarch64": {"signature": signature, "url": url}},
    }
    json.dump(feed, sys.stdout, indent=2)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
