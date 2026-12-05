import argparse
import json
import statistics
import sys
from datetime import datetime, timezone
from pathlib import Path
from string import Template

SCHEMA = 2
PLATFORMS = [("linux", "Linux"), ("macos", "macOS"), ("windows", "Windows")]
KINDS = ["corrections", "repetition", "lists", "paragraphs", "fillers", "formatting", "keep as said"]
NOISE = 0.10
FASTEST = 3
MIN_ROUNDS = 3
EVERY_ROUND = {"macos": {"load_ms"}}
SPREADS = 2
CELL_CHARS = 300
TEMPLATE = Path(__file__).with_name("perf_summary.md")
COMMENT = Path(__file__).with_name("perf_comment.md")
UNCHANGED = Path(__file__).with_name("perf_comment_unchanged.md")


def load_platforms(directory, skip=(), keep=None):
    rounds = {}
    files = Path(directory).rglob("*.json") if Path(directory).is_dir() else []
    excluded = {f"perf-result-{key}" for key in skip}
    for path in sorted(files, key=lambda p: (str(p.parent), len(p.name), p.name)):
        if excluded & set(path.relative_to(directory).parts):
            continue
        data = json.loads(path.read_text(encoding="utf-8"))
        platform = data.get("platform") if isinstance(data, dict) else None
        if platform and data.get("schema") == SCHEMA and platform not in skip and (keep is None or platform in keep):
            side = "main" if path.parent.name == "main" else "head"
            group = "confirm" if path.parent.parent.name == "confirm" else "first"
            rounds.setdefault((group, side), {}).setdefault(data["platform"], []).append(data)
    sides = {}
    for side in ("head", "main"):
        found = {key: combine(runs) for key, runs in rounds.get(("first", side), {}).items()}
        for key, runs in rounds.get(("confirm", side), {}).items():
            if key in found:
                found[key]["confirm"] = combine(runs)
        sides[side] = found
    return sides


def median(values):
    first = values[0]
    if isinstance(first, dict):
        return {
            key: median([v[key] for v in values if isinstance(v, dict) and key in v]) for key, value in first.items()
        }
    numbers = [v for v in values if isinstance(v, (int, float)) and not isinstance(v, bool)]
    if isinstance(first, bool) or not isinstance(first, (int, float)) or len(numbers) != len(values):
        return first
    return statistics.median_low(numbers)


def answers(run):
    return {s["id"]: (s.get("llm") or {}).get("answer") for s in run.get("scenarios", [])}


TIMINGS = "round rounds // 4 + 1, fastest first: the second fastest of 5 rounds, the fastest of 3 or fewer"


def quick(values):
    return sorted(values)[len(values) // 4]


def take_timings(runs, combined):
    for section, keys in (("transcription", ("load_ms", "time_ms")), ("cleanup", ("rules_ms",))):
        for key in keys:
            combined[section][key] = quick([run[section][key] for run in runs])
    t = combined["transcription"]
    if t.get("time_ms"):
        t["realtime"] = t["audio_s"] * 1000 / t["time_ms"]
    if all(run["cleanup"].get("llm") for run in runs):
        for key in ("median_ms", "p90_ms"):
            combined["cleanup"]["llm"][key] = quick([run["cleanup"]["llm"][key] for run in runs])


def combine(runs):
    combined = median(runs)
    take_timings(runs, combined)
    first = answers(runs[0])
    combined["rounds"] = len(runs)
    per_run = [{row[0]: row[2] for row in transcription(run) + cleanup(run)} for run in runs]
    combined["round_values"] = {
        row[0]: [values[row[0]] for values in per_run]
        for row in transcription(combined) + cleanup(combined)
        if all(row[0] in values for values in per_run)
    }
    combined["unsteady"] = sorted(id for id in first if any(answers(r).get(id) != first[id] for r in runs[1:]))
    outcomes = {}
    for run in runs:
        for s in run.get("scenarios", []):
            for path in ("rules", "llm"):
                if s.get(path):
                    outcomes.setdefault(s["id"], {}).setdefault(path, []).append(bool(s[path]["passed"]))
    combined["scenario_rounds"] = outcomes
    return combined


def ms(value):
    if value >= 10_000:
        return f"{value / 1000:.1f} s"
    if value >= 100:
        return f"{value:.0f} ms"
    return f"{value:.2f} ms"


def times(value):
    return f"{value:.2f}× real time" if value < 10 else f"{value:.0f}× real time"


def percent(value):
    return f"{value * 100:.1f}%"


def transcription(platform):
    t = platform["transcription"]
    return [
        ("load_ms", "Load the speech model", t["load_ms"], ms, "time", 20.0),
        ("time_ms", "Time to text", t["time_ms"], ms, "time", 20.0),
        ("realtime", "Speed", t["realtime"], times, "rate", 0.5),
        ("wer", "Words wrong", t["wer"], percent, "error", 0.005),
    ]


def cleanup(platform):
    c = platform["cleanup"]
    rows = [("rules_ms", "Rules, every scenario once", c["rules_ms"], ms, "time", 0.2)]
    llm = c.get("llm")
    if llm:
        if llm.get("calls"):
            rows += [
                ("llm_median_ms", "Language model, typical call", llm["median_ms"], ms, "time", 200.0),
                ("llm_p90_ms", "Language model, slowest 10% of calls", llm["p90_ms"], ms, "time", 200.0),
            ]
        rows += [
            (
                "llm_rejected",
                "Answers rejected, rules used instead",
                llm["rejected"],
                lambda v: f"{v:.0f}/{llm['calls']}",
                "count",
                0.5,
                llm["calls"],
            ),
        ]
    return rows


def separate(now, before, kind="count"):
    if not now or not before or len(now) < 2 or len(before) < 2:
        return True
    if kind in ("time", "rate"):
        now, before = (sorted(values, reverse=kind == "rate")[:FASTEST] for values in (now, before))
    return min(now) > max(before) or max(now) < min(before)


def beyond_noise(now, before, floor):
    return bool(before) and fold(now, before) > NOISE and abs(now - before) > floor


def fold(now, before):
    low, high = sorted((now, before))
    return high / low - 1 if low > 0 else 0


def is_worse(now, before, kind):
    return {"time": now > before, "rate": now < before, "error": now > before, "count": now > before}[kind]


def change(now, before, kind, floor, apart=True, width=0.0):
    if before is None:
        return "", None
    worse = is_worse(now, before, kind)
    if kind in ("error", "count"):
        delta = now - before
        text = f" ({delta * 100:+.1f} pts)" if kind == "error" else f" ({delta:+.0f})"
        flagged = abs(delta) > floor
    else:
        ratio = now / before - 1 if before else 0
        text = f" ({ratio:+.0%})"
        flagged = beyond_noise(now, before, floor) and fold(now, before) > SPREADS * width
    if not flagged or not apart:
        return "", None
    return text.replace(")", " ⚠️)" if worse else " 🟢)"), "worse" if worse else "better"


def by_metric(section, platform):
    return {row[0]: row for row in section(platform)} if platform else {}


def judge(section, now_platform, before_platform, metric):
    now = by_metric(section, now_platform).get(metric)
    old = by_metric(section, before_platform).get(metric)
    if now is None or old is None or list(old[6:]) != list(now[6:]):
        return "", None
    _, _, value, _, kind, floor, *_ = now
    rounds_now = now_platform.get("round_values", {}).get(metric)
    rounds_before = before_platform.get("round_values", {}).get(metric)
    if kind in ("time", "rate") and min(len(rounds_now or []), len(rounds_before or [])) < MIN_ROUNDS:
        return "", None
    every_round = metric in EVERY_ROUND.get(now_platform.get("platform"), ())
    apart = separate(rounds_now, rounds_before, "count" if every_round else kind)
    return change(value, old[2], kind, floor, apart, spread(rounds_now, rounds_before, kind))


def width(values, kind):
    if kind not in ("time", "rate"):
        return None
    fastest = sorted(values or [], reverse=kind == "rate")[:FASTEST]
    if len(fastest) < 2 or min(fastest) <= 0:
        return None
    return max(fastest) / min(fastest) - 1


def spread(now, before, kind):
    return max((w for w in (width(now, kind), width(before, kind)) if w is not None), default=0)


def with_spread(text, platform, metric, kind):
    w = width((platform or {}).get("round_values", {}).get(metric), kind)
    if w is None:
        return text
    shown = "<1%" if 0 < w < 0.005 else f"{w * 100:.0f}%"
    return f"{text}, spread {shown}"


def confirmed(section, now_platform, before_platform, metric):
    text, flag = judge(section, now_platform, before_platform, metric)
    if not flag:
        return "", None
    again = judge(section, now_platform.get("confirm"), (before_platform or {}).get("confirm"), metric)[1]
    return (text, flag) if again == flag else ("", None)


def needs_confirmation(directory):
    sides = load_platforms(directory)
    return any(
        judge(section, now_platform, sides["main"][key], metric)[1]
        for key, now_platform in sides["head"].items()
        if key in sides["main"]
        for section in (transcription, cleanup)
        for metric in by_metric(section, now_platform)
    )


def metric_table(section, current, baseline, flags, ref="main"):
    columns = [(key, label) for key, label in PLATFORMS if key in current]
    order = {}
    for key, _ in columns:
        for row in section(current[key]):
            order.setdefault(row[0], row[1])
    lines = ["| | " + " | ".join(label for _, label in columns) + " |", "| --- |" + " ---: |" * len(columns)]
    for metric, name in order.items():
        cells = []
        for key, label in columns:
            now = by_metric(section, current[key]).get(metric)
            old = by_metric(section, baseline.get(key)).get(metric)
            if now is None:
                cells.append("—")
                continue
            _, _, value, show, kind, floor, *basis = now
            shown = with_spread(show(value), current[key], metric, kind)
            if old and list(old[6:]) != basis:
                cells.append(f"{shown} ({ref}: {with_spread(old[3](old[2]), baseline.get(key), metric, kind)})")
                continue
            text, flag = confirmed(section, current[key], baseline.get(key), metric)
            if flag == "worse":
                flags.append(f"{name} on {label}")
            if old and baseline.get(key) is not current[key]:
                change_text = f", {text.strip()[1:-1]}" if text else ""
                before = with_spread(old[3](old[2]), baseline.get(key), metric, kind)
                cells.append(f"{shown} ({ref}: {before}{change_text})")
            else:
                cells.append(shown + text)
        lines.append(f"| {name} | " + " | ".join(cells) + " |")
    return lines


def tally(platform, path):
    counts = {}
    for s in platform.get("scenarios", []):
        result = s.get(path)
        if result is None:
            continue
        passed, total = counts.get(s["kind"], (0, 0))
        counts[s["kind"]] = (passed + bool(result["passed"]), total + 1)
    return counts


def kinds(*platforms):
    seen = {s["kind"] for p in platforms for s in p.get("scenarios", [])}
    return [k for k in KINDS if k in seen] + sorted(seen - set(KINDS))


def scenario_table(current, baseline):
    columns = [(key, label) for key, label in PLATFORMS if key in current]
    lines = [
        "| | " + " | ".join(f"{label}: rules / with model" for _, label in columns) + " |",
        "| --- |" + " ---: |" * len(columns),
    ]
    scenario_kinds = {s["id"]: s["kind"] for p in current.values() for s in p.get("scenarios", [])}
    for kind in kinds(*current.values()):
        cells = []
        for key, _ in columns:
            parts = []
            for path in ("rules", "llm"):
                passed, total = tally(current[key], path).get(kind, (0, 0))
                if not total:
                    parts.append("—")
                    continue
                text = f"{passed}/{total}"
                before = tally(baseline[key], path).get(kind) if key in baseline else None
                moved = sum(
                    1 if passes else -1
                    for scenario, where, passes in platform_flips(current[key], baseline.get(key))
                    if where == path and scenario_kinds.get(scenario) == kind
                )
                if before and before[1] != total:
                    text += f" (was {before[0]}/{before[1]})"
                elif before and moved:
                    text += f" ({moved:+d})"
                parts.append(text)
            cells.append(" / ".join(parts))
        lines.append(f"| {kind.capitalize()} | " + " | ".join(cells) + " |")
    return lines


def results(platform, path):
    return {s["id"]: s[path]["passed"] for s in platform.get("scenarios", []) if s.get(path)}


def steady(platform, path):
    if "scenario_rounds" not in platform:
        return results(platform, path)
    seen = {}
    for part in (platform, platform.get("confirm") or {}):
        for scenario, by_path in part.get("scenario_rounds", {}).items():
            seen.setdefault(scenario, []).extend(by_path.get(path, []))
    return {scenario: outcomes[0] for scenario, outcomes in seen.items() if outcomes and len(set(outcomes)) == 1}


def platform_flips(now_platform, before_platform):
    if not before_platform or now_platform is before_platform:
        return []
    found = []
    for path in ("rules", "llm"):
        now, before = steady(now_platform, path), steady(before_platform, path)
        for scenario in sorted(now.keys() & before.keys()):
            if now[scenario] != before[scenario]:
                found.append((scenario, path, now[scenario]))
    return found


def flips(current, baseline):
    names = {"rules": "rules only", "llm": "with the language model"}
    changes = {}
    for key, label in PLATFORMS:
        if key in current:
            for scenario, path, passes in platform_flips(current[key], baseline.get(key)):
                changes.setdefault((scenario, names[path], passes), []).append(label)
    return [(scenario, name, passes, labels) for (scenario, name, passes), labels in sorted(changes.items())]


def flip_line(scenario, name, passes, labels):
    state = "now passes" if passes else "now fails"
    return f"- {'🟢' if passes else '❌'} `{scenario}` {state} {name} on {', '.join(labels)}"


def cell(text):
    text = text.replace("\n", "⏎").replace("|", "\\|")
    return text if len(text) <= CELL_CHARS else text[: CELL_CHARS - 1] + "…"


def failures(current):
    rows = {}
    for key, label in PLATFORMS:
        for s in current.get(key, {}).get("scenarios", []):
            for path, name in [("rules", "rules"), ("llm", "with model")]:
                result = s.get(path)
                if not result or result["passed"]:
                    continue
                entry = (s["kind"], s["id"], name, result["text"], "; ".join(result["failures"]))
                rows.setdefault(entry, (s["raw"], []))[1].append(label)
    if not rows:
        return []
    lines = ["| Kind | Scenario | Path | Platforms | Said | Got | Why |", "| --- | --- | --- | --- | --- | --- | --- |"]
    order = {k: i for i, k in enumerate(KINDS)}
    ranked = sorted(rows.items(), key=lambda item: (order.get(item[0][0], 99), item[0][1:]))
    for (kind, scenario, name, text, why), (raw, labels) in ranked:
        got = cell(text) or "(nothing)"
        lines.append(f"| {kind} | `{scenario}` | {name} | {', '.join(labels)} | {cell(raw)} | {got} | {why} |")
    return lines


def summary(current):
    out = {}
    for key, platform in current.items():
        out[key] = {
            "transcription": {metric: round(value, 4) for metric, _, value, *_ in transcription(platform)},
            "cleanup": {metric: round(value, 4) for metric, _, value, *_ in cleanup(platform)},
            "scenarios_failing": {
                path: sorted(id for id, passed in results(platform, path).items() if not passed)
                for path in ("rules", "llm")
                if results(platform, path)
            },
        }
    return out


def models(platforms):
    for platform in platforms.values():
        return platform.get("models", {})
    return {}


def block(*lines):
    return "\n".join(["", *lines]) if lines else ""


def labels(keys):
    return ", ".join(label for key, label in PLATFORMS if key in keys)


def unchanged(baseline_doc, run_url, head_sha, not_measured):
    values = {
        "commit": head_sha[:7] or "this branch",
        "ref": (baseline_doc or {}).get("ref") or "main",
        "sha": ((baseline_doc or {}).get("head_sha") or "")[:7],
        "platforms": labels(not_measured),
        "run": f"[Full report]({run_url})" if run_url else "",
    }
    return Template(UNCHANGED.read_text(encoding="utf-8")).substitute(values).strip("\n") + "\n"


def compared(baseline_doc, current, same_build):
    baseline = dict((baseline_doc or {}).get("platforms", {}))
    alike = [key for key in same_build if key in current] if baseline_doc else []
    for key in alike:
        baseline[key] = current[key]
    return baseline, alike


def render(current, baseline_doc, run_url, head_sha="", same_build=(), not_measured=()):
    if not current and {key for key, _ in PLATFORMS} <= set(not_measured):
        return unchanged(baseline_doc, run_url, head_sha, not_measured)
    baseline, alike = compared(baseline_doc, current, same_build)
    sha = ((baseline_doc or {}).get("head_sha") or "")[:7]
    ref = (baseline_doc or {}).get("ref") or "main"
    rounds = max((p.get("rounds", 1) for p in current.values()), default=1)
    measured = [key for key in baseline if key in current and key not in alike]
    if measured:
        comparison = (
            f"Compared with `{ref}` at `{sha}`, measured in the same job on the same runner as this branch, "
            f"taking turns over {rounds} round{'' if rounds == 1 else 's'} each. A faster or slower runner slows both alike, so the difference is the code."
        )
    elif alike:
        comparison = f"Compared with `{ref}` at `{sha}`."
    elif sha:
        comparison = (
            f"Not compared: `{ref}` at `{sha}` could not be built or measured on any platform, "
            "or wrote results in another format."
        )
    else:
        comparison = "Not compared: no build of `main` was measured in this run."
    uncompared = [label for key, label in PLATFORMS if key in current and key not in baseline]
    if baseline and uncompared:
        comparison += (
            f" Not compared on {', '.join(uncompared)}: `{ref}` could not be built or measured there, "
            "or wrote results in another format."
        )
    missing = [label for key, label in PLATFORMS if key not in current and key not in not_measured]
    notes = []
    if not_measured:
        notes.append(
            f"Not measured on {labels(not_measured)}: this branch changes only code built into `perf`, "
            f"and its build there is the same as `{ref}`'s, so it performs the same."
        )
    if alike:
        notes.append(
            f"On {labels(alike)} this branch's `perf` build is the same as `{ref}`'s, so `{ref}` was not run again there: "
            "the same program on the same inputs performs the same, so every difference is zero by construction. "
            "Both would run with this branch's speech runtime, models, language model server and scenarios, "
            "so a change to one of those shared inputs cannot show as a difference."
        )
    flags = []
    transcription_rows = metric_table(transcription, current, baseline, flags, ref)
    cleanup_rows = metric_table(cleanup, current, baseline, flags, ref)
    changed = flips(current, baseline)
    worse = [flip for flip in changed if not flip[2]]
    if not baseline:
        verdict = ["Nothing to compare with yet."]
    elif not flags and not worse:
        verdict = ["No regressions beyond the noise margin."]
    else:
        verdict = []
        if flags:
            verdict.append(f"Worse than {ref}: {'; '.join(flags)}.")
        if worse:
            verdict.append(f"{len(worse)} scenario result(s) got worse; see Changes from {ref}.")
    failing = failures(current)
    used = models(current)
    footer = (
        f"Models are the defaults in `packages/core/defaults.json`: speech `{used.get('speech')}`, "
        f"language model `{used.get('cleanup')}`."
    )
    unsteady = []
    ran = {key: value for key, value in baseline.items() if key not in alike}
    for build, platforms in (("this branch", current), (f"`{ref}`", ran)):
        counts = [
            f"{len(platforms[key]['unsteady'])} on {label}"
            for key, label in PLATFORMS
            if platforms.get(key, {}).get("unsteady")
        ]
        if counts:
            unsteady.append(f"{build}: {', '.join(counts)}")
    if unsteady:
        footer += (
            f" The language model gave different answers between rounds to scenarios ({'; '.join(unsteady)}), "
            "so those results can change without a code change."
        )
    before = models(baseline)
    if baseline and before and (before.get("speech"), before.get("cleanup_digest")) != (
        used.get("speech"),
        used.get("cleanup_digest"),
    ):
        footer += f" `{ref}` was measured with speech `{before.get('speech')}`, language model `{before.get('cleanup')}`."
    values = {
        "commit": head_sha[:7] or "this branch",
        "comparison": comparison,
        "noise": f"{NOISE:.0%}",
        "missing": block(
            *(
                line
                for note in ([f"⚠️ No results from {', '.join(missing)}: that job failed or was cancelled."] if missing else [])
                + notes
                for line in ("", note)
            )
        ),
        "seconds": next((round(p["transcription"]["audio_s"]) for p in current.values()), 0),
        "transcription": "\n".join(transcription_rows),
        "cleanup": "\n".join(cleanup_rows),
        "scenarios": "\n".join(scenario_table(current, baseline)),
        "changes": block("", f"#### Changes from {ref}", "", *[flip_line(*flip) for flip in changed]) if changed else "",
        "verdict": "\n".join(verdict),
        "failures": block(
            "", "<details><summary>Scenarios that fail on this branch</summary>", "", *failing, "", "</details>"
        )
        if failing
        else "",
        "json": block(
            "",
            "<details><summary>Summary as JSON</summary>",
            "",
            "```json",
            json.dumps(summary(current), indent=1, ensure_ascii=False),
            "```",
            "",
            "</details>",
        ),
        "models": footer,
        "run": f"[Run]({run_url})" if run_url else "",
    }
    body = Template(TEMPLATE.read_text(encoding="utf-8")).substitute(values)
    lines = []
    for line in body.splitlines():
        if line or (lines and lines[-1]):
            lines.append(line)
    return "\n".join(lines).strip("\n") + "\n"


def comment(current, baseline_doc, run_url, head_sha="", same_build=(), not_measured=()):
    if not current and {key for key, _ in PLATFORMS} <= set(not_measured):
        return unchanged(baseline_doc, run_url, head_sha, not_measured)
    baseline, alike = compared(baseline_doc, current, same_build)
    sha = ((baseline_doc or {}).get("head_sha") or "")[:7]
    ref = (baseline_doc or {}).get("ref") or "main"
    if not current:
        rows = ["| |", "| --- |", "| No results from any platform |"]
    else:
        rows = metric_table(transcription, current, baseline, [], ref)
        rows += metric_table(cleanup, current, baseline, [], ref)[2:]
        rows += [
            line.replace("| ", "| Scenarios: ", 1).replace(" |", ", rules / model |", 1)
            for line in scenario_table(current, baseline)[2:]
        ]
        for key, label in PLATFORMS:
            if key in alike:
                rows[0] = rows[0].replace(f"| {label} |", f"| {label}: same build as `{ref}` |")
    values = {
        "commit": head_sha[:7] or "this branch",
        "against": f" vs `{ref}` at `{sha}`" if baseline and sha else "",
        "table": "\n".join(rows),
        "run": f"[Full report]({run_url})" if run_url else "",
    }
    return Template(COMMENT.read_text(encoding="utf-8")).substitute(values).strip("\n") + "\n"


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--needs-confirmation":
        sys.exit(0 if needs_confirmation(sys.argv[2]) else 3)
    parser = argparse.ArgumentParser()
    parser.add_argument("results")
    parser.add_argument("--main-sha", default="")
    parser.add_argument("--main-ref", default="main")
    parser.add_argument("--pr", type=int)
    parser.add_argument("--complete", action="store_true")
    parser.add_argument("--head-sha", required=True)
    parser.add_argument("--run-url", default="")
    parser.add_argument("--out-json", required=True)
    parser.add_argument("--out-md", required=True)
    parser.add_argument("--out-summary")
    parser.add_argument("--same-build", default="")
    parser.add_argument("--not-measured", default="")
    parser.add_argument("--measured")
    arguments = parser.parse_args()
    same_build = arguments.same_build.split()
    not_measured = arguments.not_measured.split()
    kept = None if arguments.measured is None else set(arguments.measured.split())
    skip = set(not_measured) | ({key for key, _ in PLATFORMS} - kept if kept is not None else set())
    sides = load_platforms(arguments.results, skip, None if kept is None else kept - set(not_measured))
    current = sides["head"]
    missing = [label for key, label in PLATFORMS if key not in current]
    if arguments.complete and missing:
        sys.exit(f"No results from {', '.join(missing)}")
    baseline = (
        {"head_sha": arguments.main_sha, "ref": arguments.main_ref, "platforms": sides["main"]} if arguments.main_sha else None
    )
    record = {
        "schema": SCHEMA,
        "pr": arguments.pr,
        "head_sha": arguments.head_sha,
        "recorded_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "run_url": arguments.run_url,
        "timings": TIMINGS,
        "platforms": current,
    }
    Path(arguments.out_json).write_text(json.dumps(record, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    Path(arguments.out_md).write_text(
        comment(current, baseline, arguments.run_url, arguments.head_sha, same_build, not_measured), encoding="utf-8"
    )
    if arguments.out_summary:
        Path(arguments.out_summary).write_text(
            render(
                current,
                baseline,
                arguments.run_url,
                head_sha=arguments.head_sha,
                same_build=same_build,
                not_measured=not_measured,
            ),
            encoding="utf-8",
        )


if __name__ == "__main__":
    main()
