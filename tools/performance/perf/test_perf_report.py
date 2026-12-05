import copy
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import perf_report

HERE = Path(__file__).parent


def platform(name, time_ms=1000.0, passed=True, text="Okay."):
    return {
        "schema": perf_report.SCHEMA,
        "platform": name,
        "models": {"speech": "speech-a", "cleanup": "clean-a", "cleanup_digest": "sha256:1"},
        "transcription": {"load_ms": 500.0, "time_ms": time_ms, "realtime": 11000.0 / time_ms, "wer": 0.0, "audio_s": 11.0},
        "cleanup": {
            "rules_ms": 1.0,
            "llm": {"median_ms": 9000.0, "p90_ms": 12000.0, "calls": 2, "rejected": 0},
        },
        "scenarios": [
            {
                "id": "filler-short",
                "kind": "fillers",
                "raw": "Erm. Okay",
                "rules": {"text": "Okay", "passed": True, "failures": []},
                "llm": {"text": text, "passed": passed, "failures": [] if passed else ['expected exactly "Okay"']},
            }
        ],
    }


def everywhere(**kwargs):
    return {key: platform(key, **kwargs) for key, _ in perf_report.PLATFORMS}


def confirmed(platforms):
    for key, p in list(platforms.items()):
        rounded = perf_report.combine([copy.deepcopy(p) for _ in range(3)])
        rounded["confirm"] = copy.deepcopy(rounded)
        platforms[key] = rounded
    return platforms


def doc(platforms):
    return {"schema": perf_report.SCHEMA, "head_sha": "abcdef1234", "platforms": platforms}


class Render(unittest.TestCase):
    def test_report_reads_the_format_the_benchmark_writes(self):
        source = (HERE / "src/main.rs").read_text()
        self.assertIn(f"const SCHEMA: u32 = {perf_report.SCHEMA};", source)

    def test_new_scenarios_are_not_counted_as_improvements(self):
        baseline = doc(everywhere())
        current = everywhere()
        for p in current.values():
            extra = copy.deepcopy(p["scenarios"][0])
            extra["id"] = "filler-new"
            p["scenarios"].append(extra)
        body = perf_report.render(current, baseline, "")
        self.assertIn("| Fillers | 2/2 (was 1/1) / 2/2 (was 1/1) |", body)
        self.assertNotIn("(+1)", body)

    def test_rejections_compare_only_with_the_same_number_of_calls(self):
        baseline = doc(everywhere())
        current = everywhere()
        for p in current.values():
            p["cleanup"]["llm"].update(calls=3, rejected=1)
        body = perf_report.render(current, baseline, "")
        self.assertIn("1/3 (main: 0/2)", body)
        self.assertIn("No regressions beyond the noise margin.", body)

    def test_comment_names_the_commit_and_fills_the_template(self):
        body = perf_report.render(everywhere(), None, "https://run", head_sha="0123456789abc")
        self.assertTrue(body.startswith("## Performance for `0123456`\n"))
        self.assertNotIn("$", body)
        self.assertNotIn("\n\n\n", body)
        self.assertTrue(body.endswith("[Run](https://run)\n"))

    def test_without_a_build_of_main(self):
        body = perf_report.render(everywhere(), None, "")
        self.assertIn("Not compared: no build of `main` was measured in this run.", body)
        self.assertIn("Nothing to compare with yet.", body)
        self.assertNotIn("⚠️)", body)

    def test_main_that_could_not_be_measured_is_reported_not_hidden(self):
        body = perf_report.render(everywhere(), doc({}), "")
        self.assertIn("Not compared: `main` at `abcdef1` could not be built or measured on any platform", body)
        self.assertIn("Nothing to compare with yet.", body)

    def test_comparison_names_the_same_runner_and_rounds(self):
        current = {key: dict(p, rounds=3) for key, p in everywhere().items()}
        body = perf_report.render(current, doc(everywhere()), "")
        self.assertIn("Compared with `main` at `abcdef1`, measured in the same job on the same runner", body)
        self.assertIn("over 3 rounds each", body)

    def test_one_round_is_singular(self):
        body = perf_report.render(everywhere(), doc(everywhere()), "")
        self.assertIn("over 1 round each", body)

    def test_platform_without_main_is_named(self):
        baseline = everywhere()
        del baseline["windows"]
        body = perf_report.render(everywhere(), doc(baseline), "")
        self.assertIn("Not compared on Windows", body)

    def test_unsteady_answers_are_named(self):
        current = everywhere()
        current["linux"]["unsteady"] = ["filler-short"]
        body = perf_report.render(current, doc(everywhere()), "")
        self.assertIn("different answers between rounds to scenarios (this branch: 1 on Linux)", body)

    def test_unsteady_answers_on_main_are_named(self):
        baseline = everywhere()
        baseline["macos"]["unsteady"] = ["filler-short", "list-counted"]
        body = perf_report.render(everywhere(), doc(baseline), "")
        self.assertIn("different answers between rounds to scenarios (`main`: 2 on macOS)", body)

    def test_a_stacked_base_is_named_when_call_counts_differ(self):
        baseline = dict(doc(everywhere()), ref="feature-parent")
        current = everywhere()
        for p in current.values():
            p["cleanup"]["llm"].update(calls=3, rejected=1)
        body = perf_report.render(current, baseline, "")
        self.assertIn("1/3 (feature-parent: 0/2)", body)
        self.assertNotIn("(main:", body)

    def test_a_stacked_base_is_named_for_its_branch(self):
        baseline = dict(doc(confirmed(everywhere(time_ms=500.0))), ref="feature-parent")
        body = perf_report.render(confirmed(everywhere()), baseline, "")
        self.assertIn("Compared with `feature-parent` at `abcdef1`", body)
        self.assertIn("Worse than feature-parent: Time to text on Linux", body)
        self.assertNotIn("main", body.split("### Verdict")[1].split("<details>")[0])

    def test_missing_platform_is_named(self):
        current = everywhere()
        del current["macos"]
        body = perf_report.render(current, None, "")
        self.assertIn("No results from macOS", body)
        self.assertNotIn("| macOS", body)

    def test_platforms_left_unmeasured_as_the_same_build_are_not_missing(self):
        current = everywhere()
        del current["macos"]
        body = perf_report.render(current, doc(everywhere()), "", not_measured=["macos"])
        self.assertNotIn("No results from", body)
        self.assertIn("Not measured on macOS: this branch changes only code built into `perf`", body)
        self.assertNotIn("| macOS", body)

    def test_a_same_build_is_compared_with_itself(self):
        current = confirmed(everywhere(time_ms=1300.0))
        body = perf_report.render(current, doc(confirmed(everywhere())), "", same_build=["linux", "windows"])
        self.assertIn("On Linux, Windows this branch's `perf` build is the same as `main`'s, so `main` was not run again", body)
        self.assertIn("\n\nOn Linux, Windows", body)
        self.assertIn("Both would run with this branch's speech runtime, models, language model server and scenarios", body)
        self.assertIn("| Time to text | 1300 ms, spread 0% | 1300 ms, spread 0% (main: 1000 ms, spread 0%, +30% ⚠️) | 1300 ms, spread 0% |", body)
        self.assertIn("Worse than main: Time to text on macOS; Speed on macOS.", body)

    def test_a_same_build_still_names_a_platform_main_could_not_run_on(self):
        current = everywhere()
        current["linux"]["unsteady"] = ["filler-short"]
        body = perf_report.render(current, doc({}), "", same_build=["linux"])
        self.assertIn("Not compared on macOS, Windows: `main` could not be built or measured there", body)
        self.assertIn("(this branch: 1 on Linux)", body)
        self.assertNotIn("`main`: 1 on Linux", body)

    def test_every_build_the_same_shows_no_difference(self):
        current = everywhere(time_ms=1300.0)
        current["linux"]["scenarios"][0]["llm"]["passed"] = False
        body = perf_report.render(current, doc({}), "", same_build=["linux", "macos", "windows"])
        self.assertIn("Compared with `main` at `abcdef1`.", body)
        self.assertNotIn("%)", body)
        self.assertNotIn("now fails", body)
        self.assertIn("No regressions beyond the noise margin.", body)

    def test_a_same_build_without_main_results_is_not_named(self):
        current = everywhere()
        body = perf_report.render(current, None, "", same_build=["linux"])
        self.assertNotIn("build is the same", body)

    def test_a_missing_platform_and_a_same_build_are_separate_paragraphs(self):
        current = everywhere()
        del current["windows"]
        body = perf_report.render(current, doc(everywhere()), "", same_build=["linux"])
        self.assertIn("that job failed or was cancelled.\n\nOn Linux", body)

    def test_slower_beyond_noise_is_flagged(self):
        body = perf_report.render(confirmed(everywhere(time_ms=1300.0)), doc(confirmed(everywhere())), "")
        self.assertIn("1300 ms, spread 0% (main: 1000 ms, spread 0%, +30% ⚠️)", body)
        self.assertIn("Worse than main: Time to text on Linux", body)

    def test_small_changes_are_noise(self):
        body = perf_report.render(confirmed(everywhere(time_ms=1050.0)), doc(confirmed(everywhere())), "")
        self.assertIn("| Time to text | 1050 ms, spread 0% (main: 1000 ms, spread 0%) | 1050 ms, spread 0% (main: 1000 ms, spread 0%) | 1050 ms, spread 0% (main: 1000 ms, spread 0%) |", body)
        self.assertIn("No regressions beyond the noise margin.", body)

    def test_a_change_that_is_not_confirmed_is_not_shown(self):
        body = perf_report.render(everywhere(time_ms=1300.0), doc(everywhere()), "")
        self.assertIn("| Time to text | 1300 ms (main: 1000 ms) | 1300 ms (main: 1000 ms) | 1300 ms (main: 1000 ms) |", body)
        self.assertIn("No regressions beyond the noise margin.", body)

    def test_a_change_the_confirming_rounds_do_not_repeat_is_not_shown(self):
        current = everywhere(time_ms=1300.0)
        for p in current.values():
            p["confirm"] = platform(p["platform"], time_ms=1000.0)
        body = perf_report.render(current, doc(confirmed(everywhere())), "")
        self.assertIn("| Time to text | 1300 ms (main: 1000 ms, spread 0%) | 1300 ms (main: 1000 ms, spread 0%) | 1300 ms (main: 1000 ms, spread 0%) |", body)
        self.assertNotIn("Worse than", body)

    def test_rows_compare_by_key_not_label(self):
        baseline = doc(everywhere(time_ms=500.0))
        original = perf_report.transcription

        def renamed(p):
            return [(key, label.upper(), *rest) for key, label, *rest in original(p)]

        try:
            perf_report.transcription = renamed
            body = perf_report.render(confirmed(everywhere()), doc(confirmed(baseline["platforms"])), "")
        finally:
            perf_report.transcription = original
        self.assertIn("1000 ms, spread 0% (main: 500 ms, spread 0%, +100% ⚠️)", body)

    def test_scenario_that_stops_passing(self):
        body = perf_report.render(everywhere(passed=False, text="Okay!"), doc(everywhere()), "")
        self.assertIn("❌ `filler-short` now fails with the language model on Linux, macOS, Windows", body)
        self.assertIn("1 scenario result(s) got worse", body)
        self.assertIn("| fillers | `filler-short` | with model | Linux, macOS, Windows | Erm. Okay | Okay! |", body)

    def test_different_models_are_named(self):
        baseline = doc(everywhere())
        for p in baseline["platforms"].values():
            p["models"] = {"speech": "speech-b", "cleanup": "clean-b", "cleanup_digest": "sha256:2"}
        body = perf_report.render(everywhere(), baseline, "")
        self.assertIn("`main` was measured with speech `speech-b`, language model `clean-b`", body)


class Comment(unittest.TestCase):
    def failing(self, count, text):
        current = everywhere()
        for key, p in current.items():
            template = p["scenarios"][0]
            p["scenarios"] = []
            for i in range(count):
                s = copy.deepcopy(template)
                s["id"] = f"case-{i}"
                s["llm"] = {"text": f"{key} {text}", "passed": False, "failures": ["nope"]}
                p["scenarios"].append(s)
        return current

    def test_the_comment_is_one_table(self):
        current = {key: perf_report.combine([platform(key, time_ms=t, passed=False) for t in (1300.0, 1310.0, 1339.0)]) for key, _ in perf_report.PLATFORMS}
        main = {key: perf_report.combine([platform(key, time_ms=t) for t in (1000.0, 1100.0, 1200.0)]) for key, _ in perf_report.PLATFORMS}
        body = perf_report.comment(current, doc(main), "https://run", head_sha="0123456789")
        lines = body.splitlines()
        self.assertEqual(lines[0], "## Performance for `0123456` vs `main` at `abcdef1`")
        self.assertEqual(lines[2], "| | Linux | macOS | Windows |")
        self.assertEqual(lines[-1], "[Full report](https://run)")
        self.assertTrue(all(line.startswith("|") for line in lines[2:-2]))
        self.assertIn("| Time to text | 1300 ms, spread 3% (main: 1000 ms, spread 20%) |", body)
        self.assertIn("| Scenarios: Fillers, rules / model | 1/1 / 0/1 (-1) |", body)
        self.assertNotIn("Verdict", body)
        self.assertNotIn("<details>", body)

    def test_a_same_build_is_named_in_its_column(self):
        body = perf_report.comment(everywhere(), doc(everywhere()), "", same_build=["linux", "windows"])
        self.assertIn("| | Linux: same build as `main` | macOS | Windows: same build as `main` |", body)
        self.assertIn("| Time to text | 1000 ms | 1000 ms (main: 1000 ms) | 1000 ms |", body)

    def test_a_comment_without_main_names_no_base(self):
        body = perf_report.comment(everywhere(), None, "")
        self.assertTrue(body.startswith("## Performance for `this branch`\n\n| |"))
        self.assertNotIn("Full report", body)

    def test_cells_are_escaped_and_shortened(self):
        self.assertEqual(perf_report.cell("a|b\nc"), "a\\|b⏎c")
        self.assertEqual(len(perf_report.cell("z" * 1000)), perf_report.CELL_CHARS)


class Command(unittest.TestCase):
    def run_report(self, platforms, *extra, main=None, confirm=None, confirm_main=None):
        with tempfile.TemporaryDirectory() as temporary_dir:
            temporary_dir = Path(temporary_dir)
            for side, found in (
                ("head", platforms),
                ("main", main or {}),
                ("confirm/head", confirm or {}),
                ("confirm/main", confirm_main or {}),
            ):
                for key, runs in found.items():
                    folder = temporary_dir / "in" / f"perf-result-{key}" / side
                    folder.mkdir(parents=True)
                    for i, p in enumerate(runs if isinstance(runs, list) else [runs], 1):
                        (folder / f"{i}.json").write_text(json.dumps(p))
            process_result = subprocess.run(
                [
                    sys.executable,
                    str(HERE / "perf_report.py"),
                    str(temporary_dir / "in"),
                    "--head-sha",
                    "1234567",
                    "--out-json",
                    str(temporary_dir / "record.json"),
                    "--out-md",
                    str(temporary_dir / "comment.md"),
                    "--out-summary",
                    str(temporary_dir / "summary.md"),
                    *extra,
                ],
                capture_output=True,
                text=True,
            )
            record = json.loads((temporary_dir / "record.json").read_text()) if process_result.returncode == 0 else None
            ok = process_result.returncode == 0
            self.comment = (temporary_dir / "comment.md").read_text() if ok else ""
            body = (temporary_dir / "summary.md").read_text() if ok else ""
            return process_result, record, body

    def test_record_is_written(self):
        process_result, record, _ = self.run_report(everywhere(), "--complete")
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertEqual(record["schema"], perf_report.SCHEMA)
        self.assertIsNone(record["pr"])
        self.assertEqual(record["platforms"]["linux"]["transcription"]["time_ms"], 1000.0)

    def test_complete_refuses_a_missing_platform(self):
        current = everywhere()
        del current["windows"]
        process_result, _, _ = self.run_report(current, "--complete")
        self.assertNotEqual(process_result.returncode, 0)
        self.assertIn("No results from Windows", process_result.stderr)

    def test_nothing_measured_because_every_build_is_the_same(self):
        process_result, record, body = self.run_report(
            {},
            "--main-sha",
            "feedface99",
            "--head-sha",
            "0123456789",
            "--run-url",
            "https://run",
            "--same-build",
            "linux macos windows",
            "--not-measured",
            "linux  macos windows",
        )
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertEqual(record["platforms"], {})
        self.assertTrue(body.startswith("## Performance for `0123456`\n"))
        self.assertIn("Same build as `main` at `feedfac` on Linux, macOS, Windows: no change.", body)
        self.assertNotIn("$", body)
        self.assertTrue(body.endswith("[Full report](https://run)\n"))
        self.assertEqual(self.comment, body)

    def test_a_failed_platform_is_not_hidden_when_the_others_were_not_measured(self):
        process_result, _, body = self.run_report({}, "--main-sha", "feedface99", "--not-measured", "linux macos")
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertNotIn("no change.", body)
        self.assertIn("No results from Windows", body)
        self.assertIn("Not measured on Linux, macOS", body)
        self.assertIn("| No results from any platform |", self.comment)

    def test_results_from_an_earlier_attempt_are_ignored_for_a_platform_not_measured(self):
        process_result, record, body = self.run_report(
            everywhere(time_ms=1300.0), "--main-sha", "feedface99", "--not-measured", "windows", main=everywhere()
        )
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertNotIn("windows", record["platforms"])
        self.assertNotIn("| Windows", body)
        self.assertNotIn("Time to text on Windows", body)
        self.assertIn("Not measured on Windows", body)

    def test_timings_take_the_fastest_round_and_counts_the_median(self):
        rounds = {key: [platform(key, time_ms=t) for t in (900.0, 5000.0, 1000.0)] for key, _ in perf_report.PLATFORMS}
        for key, runs in rounds.items():
            for run, (llm, rejected) in zip(runs, ((9500.0, 2), (8000.0, 0), (9000.0, 1))):
                run["cleanup"]["llm"].update(median_ms=llm, p90_ms=llm + 1000, rejected=rejected)
        process_result, record, _ = self.run_report(rounds, "--complete")
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        linux = record["platforms"]["linux"]
        self.assertEqual(linux["transcription"]["time_ms"], 900.0)
        self.assertAlmostEqual(linux["transcription"]["realtime"], 11.0 * 1000 / 900.0)
        self.assertEqual(linux["cleanup"]["llm"]["median_ms"], 8000.0)
        self.assertEqual(linux["cleanup"]["llm"]["p90_ms"], 9000.0)
        self.assertEqual(record["timings"], perf_report.TIMINGS)
        self.assertIn("the fastest of 3 or fewer", record["timings"])
        self.assertEqual(linux["cleanup"]["llm"]["rejected"], 1)
        self.assertEqual(linux["rounds"], 3)
        self.assertEqual(linux["unsteady"], [])

    def test_ten_rounds_keep_the_first_rounds_scenarios(self):
        rounds = [platform("linux", text="first")] + [platform("linux", text=f"later {i}") for i in range(9)]
        process_result, record, _ = self.run_report({"linux": rounds})
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertEqual(record["platforms"]["linux"]["scenarios"][0]["llm"]["text"], "first")

    def test_answers_that_change_between_rounds_are_listed(self):
        steady, changed = platform("linux"), platform("linux")
        steady["scenarios"][0]["llm"]["answer"] = "Okay."
        changed["scenarios"][0]["llm"]["answer"] = "Okay!"
        process_result, record, _ = self.run_report({"linux": [steady, changed]})
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertEqual(record["platforms"]["linux"]["unsteady"], ["filler-short"])

    def test_main_from_the_same_job_is_the_comparison(self):
        main = {key: [platform(key, time_ms=t) for t in (1000.0, 1010.0, 990.0)] for key, _ in perf_report.PLATFORMS}
        head = {key: [platform(key, time_ms=t) for t in (1300.0, 1290.0, 1310.0)] for key, _ in perf_report.PLATFORMS}
        process_result, record, body = self.run_report(
            head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main
        )
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("Compared with `main` at `feedfac`", body)
        self.assertIn("1290 ms, spread 2% (main: 990 ms, spread 2%, +30% ⚠️)", body)
        self.assertEqual(record["platforms"]["linux"]["transcription"]["time_ms"], 1290.0)

    def test_main_in_another_format_is_not_compared(self):
        old = platform("linux")
        old["schema"] = perf_report.SCHEMA - 1
        process_result, _, body = self.run_report({"linux": platform("linux")}, "--main-sha", "feedface99", main={"linux": old})
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("could not be built or measured on any platform", body)

    def test_rounds_that_overlap_are_not_marked(self):
        main = {"macos": [platform("macos", time_ms=t) for t in (1800.0, 1950.0, 1760.0)]}
        head = {"macos": [platform("macos", time_ms=t) for t in (3750.0, 3200.0, 1010.0)]}
        process_result, record, body = self.run_report(head, "--main-sha", "feedface99", main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertEqual(record["platforms"]["macos"]["round_values"]["time_ms"], [3750.0, 3200.0, 1010.0])
        self.assertIn("| Time to text | 1010 ms, spread 271% (main: 1760 ms, spread 11%) |", body)
        self.assertIn("No regressions beyond the noise margin.", body)
        self.assertNotIn("Too noisy", body)

    def test_one_quick_round_does_not_set_the_result(self):
        main = {"linux": [platform("linux", time_ms=t) for t in (750.0, 1050.0, 1055.0, 1060.0, 1070.0)]}
        head = {"linux": [platform("linux", time_ms=t) for t in (1100.0, 1105.0, 1110.0, 1115.0, 1120.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("| Time to text | 1105 ms, spread 1% (main: 1050 ms, spread 41%) |", body)
        self.assertIn("No regressions beyond the noise margin.", body)

    def test_mostly_slower_rounds_are_not_hidden_by_one_quick_round(self):
        main = {"linux": [platform("linux", time_ms=t) for t in (1000.0, 1005.0, 1010.0, 1015.0, 1020.0)]}
        head = {"linux": [platform("linux", time_ms=t) for t in (1000.0, 1390.0, 1400.0, 1410.0, 1420.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("| Time to text | 1390 ms, spread 40% (main: 1005 ms, spread 1%) |", body)
        self.assertIn("No regressions beyond the noise margin.", body)

    def test_counts_whose_rounds_overlap_are_not_marked(self):
        def rejecting(n):
            p = platform("linux")
            p["cleanup"]["llm"].update(calls=10, rejected=n)
            return p

        main = {"linux": [rejecting(n) for n in (0, 1, 2)]}
        head = {"linux": [rejecting(n) for n in (1, 2, 3)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("| Answers rejected, rules used instead | 2/10 (main: 1/10) |", body)
        self.assertIn("No regressions beyond the noise margin.", body)

    def test_rounds_that_separate_are_marked(self):
        main = {"linux": [platform("linux", time_ms=t) for t in (1000.0, 1010.0, 990.0)]}
        head = {"linux": [platform("linux", time_ms=t) for t in (1150.0, 1140.0, 1160.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("1140 ms, spread 2% (main: 990 ms, spread 2%, +15% ⚠️)", body)
        self.assertNotIn("Too noisy", body)

    def test_a_slowdown_in_only_some_rounds_is_the_runner(self):
        main = {"linux": [platform("linux", time_ms=t) for t in (900.0, 1000.0, 1002.0, 1003.0, 1004.0)]}
        head = {"linux": [platform("linux", time_ms=t) for t in (1050.0, 1060.0, 1400.0, 1410.0, 1420.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("| Time to text | 1060 ms, spread 33% (main: 1000 ms, spread 11%) |", body)
        self.assertIn("No regressions beyond the noise margin.", body)

    def test_runner_spikes_do_not_make_a_regression(self):
        main = {"linux": [platform("linux", time_ms=t) for t in (1000.0, 1001.0, 999.0, 1000.0, 1002.0)]}
        head = {"linux": [platform("linux", time_ms=t) for t in (1007.0, 1008.0, 1500.0, 1510.0, 1490.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("| Time to text | 1008 ms, spread 48% (main: 1000 ms, spread <1%) |", body)
        self.assertNotIn("⚠️)", body)

    def test_a_median_change_whose_rounds_overlap_is_not_shown(self):
        main = {"linux": [platform("linux", time_ms=t) for t in (900.0, 1000.0, 1002.0, 1003.0, 1004.0)]}
        head = {"linux": [platform("linux", time_ms=t) for t in (950.0, 1060.0, 1400.0, 1410.0, 1420.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("| Time to text | 1060 ms, spread 47% (main: 1000 ms, spread 11%) |", body)
        self.assertIn("No regressions beyond the noise margin.", body)


    def test_a_separated_change_is_confirmed_by_the_second_set_of_rounds(self):
        main = {"linux": [platform("linux", time_ms=t) for t in (1000.0, 1010.0, 990.0, 1005.0, 995.0)]}
        head = {"linux": [platform("linux", time_ms=t) for t in (1300.0, 1290.0, 1310.0, 1295.0, 1305.0)]}
        noise = {"linux": [platform("linux", time_ms=t) for t in (1000.0, 1300.0, 990.0, 1295.0, 995.0)]}
        _, _, unconfirmed = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=noise, confirm_main=main)
        self.assertIn("| Time to text | 1295 ms, spread 1% (main: 995 ms, spread 1%) |", unconfirmed)
        self.assertNotIn("Worse than", unconfirmed)
        _, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertIn("1295 ms, spread 1% (main: 995 ms, spread 1%, +30% ⚠️)", body)
        self.assertIn("Worse than main: Time to text on Linux", body)

    def test_a_scenario_flips_only_when_every_round_agrees(self):
        def outcome(passed):
            return platform("linux", passed=passed)

        main = {"linux": [outcome(True) for _ in range(5)]}
        wobbly = {"linux": [outcome(False), outcome(True), outcome(True), outcome(True), outcome(True)]}
        _, _, body = self.run_report(wobbly, "--main-sha", "feedface99", main=main)
        self.assertNotIn("now fails", body)
        self.assertIn("| Fillers | 1/1 / 0/1 |", body)
        steady = {"linux": [outcome(False) for _ in range(5)]}
        _, _, body = self.run_report(steady, "--main-sha", "feedface99", main=main)
        self.assertIn("`filler-short` now fails with the language model on Linux", body)
        self.assertIn("| Fillers | 1/1 / 0/1 (-1) |", body)


    def test_one_slow_round_of_main_does_not_hide_a_real_slowdown(self):
        main = {"linux": [platform("linux", time_ms=t) for t in (1000.0, 1000.0, 1000.0, 1000.0, 1700.0)]}
        head = {"linux": [platform("linux", time_ms=1500.0) for _ in range(5)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("1500 ms, spread 0% (main: 1000 ms, spread 0%, +50% ⚠️)", body)
        self.assertIn("Worse than main: Time to text on Linux", body)

    def test_a_failed_platform_does_not_report_an_earlier_attempt(self):
        main = {key: [platform(key)] for key, _ in perf_report.PLATFORMS}
        head = {key: [platform(key)] for key, _ in perf_report.PLATFORMS}
        process_result, record, body = self.run_report(head, "--main-sha", "feedface99", "--measured", "linux windows", main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertNotIn("macos", record["platforms"])
        self.assertIn("No results from macOS: that job failed or was cancelled.", body)

    def test_a_change_within_the_runners_own_spread_is_not_shown(self):
        main = {"macos": [platform("macos", time_ms=t) for t in (1000.0, 1150.0, 1160.0, 2000.0, 2100.0)]}
        head = {"macos": [platform("macos", time_ms=t) for t in (1300.0, 1310.0, 1320.0, 1330.0, 1340.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("| Time to text | 1310 ms, spread 2% (main: 1150 ms, spread 16%) |", body)
        self.assertNotIn("⚠️)", body)

    def test_loading_the_model_must_separate_in_every_round(self):
        def loading(ms):
            p = platform("macos")
            p["transcription"]["load_ms"] = ms
            return p

        main = {"macos": [loading(t) for t in (200.0, 210.0, 205.0, 1500.0, 1590.0)]}
        head = {"macos": [loading(t) for t in (300.0, 305.0, 310.0, 315.0, 320.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("| Load the speech model | 305 ms, spread 3% (main: 205 ms, spread 5%) |", body)


    def test_time_and_speed_agree_on_a_large_slowdown_on_a_noisy_runner(self):
        main = {"macos": [platform("macos", time_ms=t) for t in (1000.0, 1300.0, 1673.0, 2500.0, 2600.0)]}
        head = {"macos": [platform("macos", time_ms=t) for t in (3900.0, 3950.0, 4000.0, 4100.0, 4200.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("Worse than main: Time to text on macOS; Speed on macOS.", body)

    def test_loading_the_model_separates_on_the_fastest_rounds_off_macos(self):
        def loading(ms):
            p = platform("windows")
            p["transcription"]["load_ms"] = ms
            return p

        main = {"windows": [loading(t) for t in (334.0, 334.0, 339.0, 349.0, 482.0)]}
        head = {"windows": [loading(t) for t in (436.0, 438.0, 440.0, 441.0, 443.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("| Load the speech model | 438 ms, spread 1% (main: 334 ms, spread 1%, +31% ⚠️) |", body)


    def test_a_build_that_made_no_language_model_calls_is_not_faster(self):
        def silent():
            p = platform("linux")
            p["cleanup"]["llm"].update(calls=0, rejected=0, median_ms=0.0, p90_ms=0.0)
            return p

        main = {"linux": [platform("linux") for _ in range(5)]}
        head = {"linux": [silent() for _ in range(5)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertNotIn("🟢)", body)
        self.assertNotIn("Language model, typical call", body)

    def test_timings_need_three_rounds_on_each_side(self):
        main = {"linux": [platform("linux", time_ms=1000.0)]}
        head = {"linux": [platform("linux", time_ms=1500.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertNotIn("⚠️)", body)

    def test_an_excluded_platforms_broken_artifact_is_not_read(self):
        head = {key: [platform(key)] for key in ("linux", "windows")}
        with tempfile.TemporaryDirectory() as temporary_dir:
            folder = Path(temporary_dir)
            for key in ("linux", "windows"):
                (folder / f"perf-result-{key}" / "head").mkdir(parents=True)
                (folder / f"perf-result-{key}" / "head" / "1.json").write_text(json.dumps(platform(key)))
            (folder / "perf-result-macos" / "head").mkdir(parents=True)
            (folder / "perf-result-macos" / "head" / "1.json").write_text("{not json")
            sides = perf_report.load_platforms(folder, skip={"macos"})
        self.assertEqual(sorted(sides["head"]), ["linux", "windows"])


    def test_time_and_speed_agree_at_the_noise_margin(self):
        main = {"linux": [platform("linux", time_ms=t) for t in (1000.0, 1001.0, 999.0, 1000.0, 1002.0)]}
        head = {"linux": [platform("linux", time_ms=t) for t in (1105.0, 1106.0, 1104.0, 1105.0, 1107.0)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertIn("Worse than main: Time to text on Linux; Speed on Linux.", body)

    def test_rounds_are_matched_by_metric_when_one_made_no_calls(self):
        silent = platform("linux")
        silent["cleanup"]["llm"].update(calls=0, rejected=0, median_ms=0.0, p90_ms=0.0)
        combined = perf_report.combine([silent] + [platform("linux") for _ in range(4)])
        self.assertEqual(combined["round_values"]["llm_rejected"], [0, 0, 0, 0, 0])
        self.assertEqual(len(combined["round_values"]["time_ms"]), 5)
        self.assertNotIn("llm_median_ms", combined["round_values"])


    def test_a_round_without_calls_does_not_make_a_rejection_regression(self):
        def rejecting(calls, rejected):
            p = platform("linux")
            p["cleanup"]["llm"].update(calls=calls, rejected=rejected)
            return p

        main = {"linux": [rejecting(20, 2) for _ in range(5)]}
        head = {"linux": [rejecting(0, 0)] + [rejecting(20, 3) for _ in range(4)]}
        process_result, _, body = self.run_report(head, "--main-sha", "feedface99", main=main, confirm=head, confirm_main=main)
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertNotIn("⚠️)", body)

    def test_only_listed_platforms_are_reported(self):
        head = {"linux": [platform("linux")], "extra": [platform("extra")]}
        process_result, record, _ = self.run_report(head, "--measured", "linux")
        self.assertEqual(process_result.returncode, 0, process_result.stderr)
        self.assertEqual(sorted(record["platforms"]), ["linux"])


class Confirmation(unittest.TestCase):
    def check(self, head, main):
        with tempfile.TemporaryDirectory() as temporary_dir:
            folder = Path(temporary_dir)
            for side, runs in (("head", head), ("main", main)):
                (folder / side).mkdir()
                for i, p in enumerate(runs, 1):
                    (folder / side / f"{i}.json").write_text(json.dumps(p))
            return subprocess.run(
                [sys.executable, str(HERE / "perf_report.py"), "--needs-confirmation", str(folder)]
            ).returncode

    def test_a_separated_change_needs_confirmation(self):
        main = [platform("linux", time_ms=t) for t in (1000.0, 1010.0, 990.0)]
        head = [platform("linux", time_ms=t) for t in (1300.0, 1290.0, 1310.0)]
        self.assertEqual(self.check(head, main), 0)

    def test_noise_needs_no_confirmation(self):
        main = [platform("linux", time_ms=t) for t in (1000.0, 1010.0, 990.0)]
        head = [platform("linux", time_ms=t) for t in (1005.0, 1300.0, 995.0)]
        self.assertEqual(self.check(head, main), 3)

    def test_without_main_nothing_needs_confirmation(self):
        self.assertEqual(self.check([platform("linux")], []), 3)

    def test_a_broken_result_is_not_read_as_no_confirmation(self):
        broken = platform("linux")
        del broken["transcription"]
        self.assertNotIn(self.check([broken], [platform("linux")]), (0, 3))


if __name__ == "__main__":
    unittest.main()
