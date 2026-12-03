"""Summarise and chart a `speechify-bench quiet` run.

    uv run --with matplotlib python -I tools/performance/bench/quiet_report.py RESULTS.jsonl OUT_DIR MANIFEST.json

Reads the JSON lines the bench wrote and the clip manifest. Recordings are
split into a "dev" half, on which thresholds are judged, and a "report" half
that every headline number and chart uses. The split is by original
recording: every piece, level and noise variant of one recording lands on
the same side. Clips whose reference transcript does not match their audio
(halves of an EARS take carry the whole take's text) count for detection but
are left out of word error rate.
Writes summary.json, summary.md and four PNG charts to OUT_DIR.
"""

import json
import pathlib
import re
import statistics
import sys

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

OLD, NEW = "#eb6834", "#2a78d6"
SURFACE, INK, MUTED, GRID = "#fcfcfb", "#0b0b0b", "#52514e", "#e4e3df"
CHOSEN = "0.35"
SECOND = "0.15"


def style(axis, title, subtitle):
    axis.set_facecolor(SURFACE)
    for side in ("top", "right"):
        axis.spines[side].set_visible(False)
    for side in ("left", "bottom"):
        axis.spines[side].set_color(GRID)
    axis.tick_params(colors=MUTED, labelsize=9)
    axis.grid(axis="y", color=GRID, linewidth=0.8)
    axis.set_axisbelow(True)
    axis.set_title(title, loc="left", fontsize=12, color=INK, pad=22, fontweight="bold")
    axis.text(0, 1.02, subtitle, transform=axis.transAxes, fontsize=9, color=MUTED)


def share(rows, test):
    return 100.0 * sum(1 for r in rows if test(r)) / len(rows) if rows else float("nan")


def group_label(row):
    level = row.get("level")
    numeric = isinstance(level, (int, float)) and not isinstance(level, bool)
    if row["kind"].startswith("whisper"):
        return f"whisper {int(level)}" if numeric else "whisper"
    if numeric:
        return f"{int(level)}"
    return "as recorded"


def tick(key):
    if key.lstrip("-").isdigit():
        return f"{key} dBFS"
    if key == "whisper":
        return "real whisper"
    if key.startswith("whisper "):
        return f"whisper\n{key.split()[1]} dBFS"
    return key


def median(values):
    """The median, or None when nothing was measured (a run without recognition)."""
    return statistics.median(values) if values else None


def origin(family):
    """The original recording a clip came from: EARS takes were cut into parts."""
    return re.sub(r"_part\d+$", "", family)


def split(key):
    """Same 64-bit FNV-1a rule as tools/performance/bench/src/quiet.rs."""
    value = 0xCBF29CE484222325
    for byte in key.encode():
        value = ((value ^ byte) * 0x100000001B3) % (1 << 64)
    return "dev" if value % 2 == 0 else "report"


def main():
    results, output_dir, manifest = (pathlib.Path(arg) for arg in sys.argv[1:4])
    output_dir.mkdir(parents=True, exist_ok=True)
    rows = [json.loads(line) for line in results.read_text().splitlines() if line.strip()]
    clips = {clip["id"]: clip for clip in json.loads(manifest.read_text())}
    for row in rows:
        clip = clips[row["id"]]
        row["split"] = split(origin(clip.get("family") or clip["id"]))
        if clip.get("source", "").startswith("EARS"):
            for key in ("old", "new"):
                row[key].pop("wer", None)
    dev = [r for r in rows if r["split"] == "dev"]
    report = [r for r in rows if r["split"] == "report"]
    speech = [r for r in report if r["label"] == "speech"]
    noise = [r for r in report if r["label"] == "nonspeech"]
    background = [r for r in report if r["label"] == "background-speech"]

    thresholds = sorted(dev[0]["sweep"], key=float) if dev else []
    sweep = {
        t: {
            "speech_kept": share([r for r in dev if r["label"] == "speech"], lambda r: r["sweep"][t]["kept"]),
            "noise_kept": share([r for r in dev if r["label"] == "nonspeech"], lambda r: r["sweep"][t]["kept"]),
        }
        for t in thresholds
    }

    def wer_of(group, key):
        values = [r[key]["wer"] for r in group if "wer" in r[key]]
        return 100.0 * statistics.mean(values) if values else None

    levels = {}
    for r in speech:
        levels.setdefault(group_label(r), []).append(r)
    order = [k for k in ("as recorded",) if k in levels]
    order += sorted((k for k in levels if k.lstrip("-").isdigit()), key=lambda k: -int(k))
    order += [k for k in ("whisper",) if k in levels]
    order += sorted((k for k in levels if k.startswith("whisper ")), key=lambda k: -int(k.split()[1]))
    by_level = {
        k: {
            "clips": len(levels[k]),
            "old_kept": share(levels[k], lambda r: r["old"]["kept"]),
            "new_kept": share(levels[k], lambda r: r["new"]["kept"]),
            "old_wer": wer_of(levels[k], "old"),
            "new_wer": wer_of(levels[k], "new"),
        }
        for k in order
    }
    kinds = {}
    for r in noise:
        kinds.setdefault(r["kind"], []).append(r)
    by_kind = {
        k: {
            "clips": len(v),
            "old_kept": share(v, lambda r: r["old"]["kept"]),
            "new_kept": share(v, lambda r: r["new"]["kept"]),
        }
        for k, v in sorted(kinds.items())
    }
    summary = {
        "wer_excluded": sorted({r["id"] for r in rows if r["label"] == "speech" and "wer" not in r["new"]}),
        "clips": len(rows),
        "dev_clips": len(dev),
        "report_clips": len(report),
        "threshold": CHOSEN,
        "sweep_dev": sweep,
        "speech": {
            "clips": len(speech),
            "old_kept": share(speech, lambda r: r["old"]["kept"]),
            "new_kept": share(speech, lambda r: r["new"]["kept"]),
            "old_wer": wer_of(speech, "old"),
            "new_wer": wer_of(speech, "new"),
        },
        "nonspeech": {
            "clips": len(noise),
            "old_kept": share(noise, lambda r: r["old"]["kept"]),
            "new_kept": share(noise, lambda r: r["new"]["kept"]),
        },
        "background_speech": {"clips": len(background), "new_kept": share(background, lambda r: r["new"]["kept"])},
        "by_level": by_level,
        "by_kind": by_kind,
        "detector_ms_median": median([r["new"]["ms"] for r in rows]),
        "asr_ms_median": median([r["new"]["asr_ms"] for r in speech if r["new"].get("asr_ms") is not None]),
    }
    (output_dir / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")

    plt.rcParams.update({"font.family": "DejaVu Sans", "figure.facecolor": SURFACE})

    if not order or not by_kind:
        print("Not enough clips in the report half to chart", file=sys.stderr)
        return

    figure, axis = plt.subplots(figsize=(8, 4.2), dpi=150)
    style(axis, "Quiet speech the app keeps", f"Share of speech recordings passed to the recogniser, by speech level (report half, {len(speech)} clips)")
    xs = range(len(order))
    for key, color, name, lift in (("old_kept", OLD, "Before: loudness trim", -12), ("new_kept", NEW, "After: voice detector + gain", 6)):
        ys = [by_level[k][key] for k in order]
        axis.plot(xs, ys, color=color, linewidth=2, marker="o", markersize=7, label=name, markeredgecolor=SURFACE, markeredgewidth=2)
        axis.annotate(f"{ys[-1]:.0f}%", (len(order) - 1, ys[-1]), textcoords="offset points", xytext=(8, lift), color=INK, fontsize=9)
    axis.set_xticks(list(xs), [tick(k) for k in order])
    axis.set_ylim(0, 105)
    axis.set_ylabel("Speech kept (%)", color=MUTED, fontsize=9)
    axis.set_xlabel("Quieter →", color=MUTED, fontsize=9, loc="right")
    axis.legend(frameon=False, fontsize=9, loc="lower left")
    figure.tight_layout()
    figure.savefig(output_dir / "speech-kept.png", facecolor=SURFACE)
    plt.close(figure)

    figure, axis = plt.subplots(figsize=(8, 4.2), dpi=150)
    style(axis, "Word error rate as speech gets quieter", "Parakeet v3 on CPU; a dropped recording counts as every word missed (report half)")
    for key, color, name, lift in (("old_wer", OLD, "Before: loudness trim", 6), ("new_wer", NEW, "After: voice detector + gain", -12)):
        ys = [by_level[k][key] for k in order]
        axis.plot(xs, ys, color=color, linewidth=2, marker="o", markersize=7, label=name, markeredgecolor=SURFACE, markeredgewidth=2)
        axis.annotate(f"{ys[-1]:.0f}%", (len(order) - 1, ys[-1]), textcoords="offset points", xytext=(8, lift), color=INK, fontsize=9)
    axis.set_xticks(list(xs), [tick(k) for k in order])
    axis.set_ylim(0, max(105, max((v for k in order for v in (by_level[k]["old_wer"] or 0, by_level[k]["new_wer"] or 0)), default=0) + 5))
    axis.set_ylabel("Word error rate (%), lower is better", color=MUTED, fontsize=9)
    axis.set_xlabel("Quieter →", color=MUTED, fontsize=9, loc="right")
    axis.legend(frameon=False, fontsize=9, loc="upper left")
    figure.tight_layout()
    figure.savefig(output_dir / "word-error-rate.png", facecolor=SURFACE)
    plt.close(figure)

    names = list(by_kind)
    figure, axis = plt.subplots(figsize=(8, max(3.2, 0.42 * len(names) + 1.6)), dpi=150)
    style(axis, "Sounds that are not speech", f"Share wrongly passed to the recogniser; lower is better (report half, {len(noise)} clips)")
    axis.grid(axis="x", color=GRID, linewidth=0.8)
    axis.grid(axis="y", visible=False)
    height = 0.36
    for offset, key, color, name in ((-height / 2 - 0.01, "old_kept", OLD, "Before"), (height / 2 + 0.01, "new_kept", NEW, "After")):
        values = [by_kind[n][key] for n in names]
        bars = axis.barh([i + offset for i in range(len(names))], values, height=height, color=color, label=name)
        for bar, value in zip(bars, values):
            axis.text(bar.get_width() + 1, bar.get_y() + bar.get_height() / 2, f"{value:.0f}%", va="center", fontsize=8, color=INK, fontfamily="DejaVu Sans")
    axis.set_yticks(range(len(names)), [n.replace("_", " ") for n in names], color=INK, fontsize=9)
    axis.invert_yaxis()
    axis.set_xlim(0, 110)
    axis.set_xlabel("Wrongly kept (%)", color=MUTED, fontsize=9)
    axis.legend(frameon=False, fontsize=9, loc="lower right")
    figure.tight_layout()
    figure.savefig(output_dir / "non-speech.png", facecolor=SURFACE)
    plt.close(figure)

    if thresholds:
        figure, axis = plt.subplots(figsize=(8, 4.2), dpi=150)
        dev_speech = [r for r in dev if r["label"] == "speech"]
        dev_noise = [r for r in dev if r["label"] == "nonspeech"]
        rule_speech = share(dev_speech, lambda r: r["new"]["kept"])
        rule_noise = share(dev_noise, lambda r: r["new"]["kept"])
        style(
            axis,
            "Choosing the detector thresholds",
            f"Development half only ({len(dev)} clips). The app's two-step rule here: {rule_speech:.0f}% speech kept, {rule_noise:.0f}% non-speech",
        )
        tx = [float(t) for t in thresholds]
        axis.plot(tx, [sweep[t]["speech_kept"] for t in thresholds], color=NEW, linewidth=2, marker="o", markersize=7, label="Speech kept (higher is better)", markeredgecolor=SURFACE, markeredgewidth=2)
        axis.plot(tx, [sweep[t]["noise_kept"] for t in thresholds], color=OLD, linewidth=2, marker="o", markersize=7, label="Non-speech wrongly kept (lower is better)", markeredgecolor=SURFACE, markeredgewidth=2)
        axis.axvline(float(CHOSEN), color=MUTED, linewidth=1, linestyle=(0, (3, 3)))
        axis.axvline(float(SECOND), color=MUTED, linewidth=1, linestyle=(0, (1, 3)))
        axis.text(float(CHOSEN) + 0.008, 52, "first look", color=MUTED, fontsize=8)
        axis.text(float(SECOND) + 0.008, 52, "second look,\nonly with sustained sound", color=MUTED, fontsize=8)
        axis.set_ylim(0, 105)
        axis.set_xlabel("Speech probability threshold", color=MUTED, fontsize=9)
        axis.set_ylabel("Clips (%)", color=MUTED, fontsize=9)
        axis.legend(frameon=False, fontsize=9, loc="center right")
        figure.tight_layout()
        figure.savefig(output_dir / "threshold.png", facecolor=SURFACE)
        plt.close(figure)

    examples_path = output_dir / "examples.json"
    if examples_path.exists():
        examples(json.loads(examples_path.read_text()), output_dir / "examples.png")

    lines = [
        f"Report half: {len(speech)} speech clips, {len(noise)} non-speech clips.",
        "",
        "| Speech level | Clips | Kept before | Kept after | WER before | WER after |",
        "|---|---:|---:|---:|---:|---:|",
    ]
    fmt = lambda v: "n/a" if v is None else f"{v:.1f}%"  # noqa: E731
    for k in order:
        b = by_level[k]
        label = tick(k)
        lines.append(f"| {label} | {b['clips']} | {fmt(b['old_kept'])} | {fmt(b['new_kept'])} | {fmt(b['old_wer'])} | {fmt(b['new_wer'])} |")
    lines += ["", "| Non-speech sound | Clips | Wrongly kept before | Wrongly kept after |", "|---|---:|---:|---:|"]
    for k, b in by_kind.items():
        lines.append(f"| {k.replace('_', ' ')} | {b['clips']} | {fmt(b['old_kept'])} | {fmt(b['new_kept'])} |")
    (output_dir / "summary.md").write_text("\n".join(lines) + "\n")
    print(json.dumps({k: summary[k] for k in ("speech", "nonspeech", "background_speech", "detector_ms_median")}, indent=2))


def examples(rows, path):
    """Each recording's loudness over time, with what each method kept."""
    figure, grid = plt.subplots(len(rows), 1, figsize=(9, 1.95 * len(rows)), dpi=150, squeeze=False)
    axes = [row[0] for row in grid]
    figure.suptitle("What each method kept, on real recordings", x=0.035, ha="left", fontsize=12, fontweight="bold", color=INK)
    for axis, row in zip(axes, rows):
        env = row["envelope_db"]
        times = [i * 0.02 for i in range(len(env))]
        floor = -90
        axis.fill_between(times, floor, env, color="#c3c2b7", linewidth=0)
        for key, color, y, name in (("old", OLD, -100, "Before"), ("new", NEW, -110, "After")):
            cut = row[key]
            if cut["kept"]:
                axis.plot([cut["start_s"], cut["end_s"]], [y, y], color=color, linewidth=6, solid_capstyle="butt")
            heard = cut["text"] if cut["kept"] else "(rejected as no speech)"
            if cut["kept"] and not heard:
                heard = "(kept; recogniser heard nothing)"
            axis.text(row["duration_s"] + 0.15, y, f"{name}: {heard[:70]}", va="center", fontsize=7.5, color=INK)
        level = row["level"]
        level = f"{level} dBFS" if isinstance(level, (int, float)) and level != 0 else "as recorded"
        kind = row["kind"].replace("_", " ").replace("soft-speech", "speech, made quieter")
        said = f'  said: "{row["reference"][:60]}"' if row["reference"] else ""
        axis.set_title(f"{kind}, {level}{said}", loc="left", fontsize=8.5, color=INK, pad=3)
        axis.set_xlim(0, max(row["duration_s"], 0.1) * 2.1)
        axis.set_ylim(-116, -5)
        axis.set_yticks([-80, -60, -40, -20])
        axis.tick_params(colors=MUTED, labelsize=7)
        for side in ("top", "right"):
            axis.spines[side].set_visible(False)
        for side in ("left", "bottom"):
            axis.spines[side].set_color(GRID)
        axis.set_xticks([t for t in range(int(row["duration_s"]) + 1)])
        axis.set_facecolor(SURFACE)
    axes[-1].set_xlabel("Seconds (grey: loudness in dBFS; bars: the part passed to the recogniser)", color=MUTED, fontsize=8)
    figure.tight_layout(rect=(0, 0, 1, 0.97))
    figure.savefig(path, facecolor=SURFACE)
    plt.close(figure)


if __name__ == "__main__":
    main()
