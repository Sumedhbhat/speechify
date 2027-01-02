# Performance gate

Every pull request is measured against its base branch on Linux, macOS and Windows, and the result is posted as one comment that is updated on each push. A row is marked ⚠️ (slower) or 🟢 (faster) only when the measurements say so with confidence; otherwise it shows the numbers without a mark.

## What is measured

The `perf` program (`tests/perf`) runs the app headlessly through the same harness as the end-to-end tests (`tests/harness`): Tauri's mock runtime, the real dictation loop, the eight fixture clips played into a fake microphone, a fake clipboard and a fake language model server that answers at once. Production code knows nothing about it.

| Row | What it is |
| --- | --- |
| Key release to pasted text | The app's own `released` span: from the key coming up to the end of the paste, for each clip. The clips are spoken ten times faster than real time, so this includes the recogniser catching up. |
| CPU time per dictation | The process's CPU time from key down to the paste, for each clip. |
| Polish step | The app's own `stage` span for the language model, against the fake server. |
| Start, until ready to dictate | From the process starting to the app reporting `Ready`, which includes checking the model's hash and loading it. |
| Speech model load | `Recognizer::load` on its own, the fastest of three loads. |
| Memory after dictating | Resident memory after all clips, the largest value seen. |

## How two builds are compared

1. The Measure job builds this branch and the base branch on the same runner. The base build gets this branch's `tests/` folders, so both are driven by the same harness, and every worker reads the same model file (`SPEECHIFY_TEST_MODELS`); if the base doesn't compile with the harness, only this branch is reported.
2. Each build runs as its own long-lived worker process. Two warm-up rounds are thrown away, then ten rounds follow. In every round both workers start afresh, dictate one throw-away clip, then the eight clips, taking turns clip by clip in A B B A order, and finally load the model three times and report their memory.
3. Each clip gives a paired ratio, head over base. A round's change is the mean of its log ratios. The estimate is the median of the rounds' changes.
4. A 95% interval comes from a bootstrap that resamples whole rounds (10,000 times, fixed seed, so the report is reproducible).
5. A row is marked only when the whole interval lies beyond ±5% and the difference is larger than a small floor (20 ms, 0.1 ms for the polish step, which takes about a millisecond against the fake server, and 5 MB).

Pairing clip by clip is what makes macOS usable: its runners drift by hundreds of milliseconds within a job, but two builds measured a few seconds apart drift together, so the ratio cancels most of it.

## How it was validated

`perf-calibrate.yml` runs three builds side by side in the same way: this commit, a second build of the same commit from another folder, and a canary with `tests/perf/canary.patch` applied, which spins for an extra 30% of the time spent in every model feed, finish, model load and language model call. Rates come from resampling ten of the twelve rounds of each job many times and judging each sample with the same rule.

Calibration run [51489041224](https://github.com/Sumedhbhat/speechify/actions/runs/51489041224), with this gate's final code: six jobs each on Linux and Windows and five on macOS, twelve rounds each. "Same build" is how often a row was marked at all when comparing a commit with a second build of itself (any mark is a false mark). "Canary" is how often the 30% canary was marked slower; its real effect differs by row, as shown. "Shifted" multiplies the second build's readings by 1.2 or 1.3, which shows what a clean 20% or 30% change would get through the same noise.

| Row | | Linux | Windows | macOS |
| --- | --- | ---: | ---: | ---: |
| Key release to pasted text | same build | 0% | 0% | 0% |
| | canary (+33%) | 100% | 100% | 100% |
| | shifted +20% / +30% | 100% / 100% | 100% / 100% | 88% / 100% |
| CPU time per dictation | same build | 0% | 0% | 0% |
| | canary (+8%) | 100% | 100% | 41% |
| | shifted +20% / +30% | 100% / 100% | 100% / 100% | 100% / 100% |
| Polish step | same build | 0% | 0% | 0% |
| | canary (+40%) | 100% | 100% | 100% |
| | shifted +20% / +30% | 85% / 100% | 100% / 100% | 47% / 99% |
| Start | same build | 0% | 0% | 0% |
| | canary (+10%) | 100% | 100% | 9% |
| | shifted +20% / +30% | 100% / 100% | 100% / 100% | 64% / 100% |
| Speech model load | same build | 0% | 0% | 0% |
| | canary (+27%) | 100% | 100% | 94% |
| | shifted +20% / +30% | 100% / 100% | 99% / 100% | 8% / 90% |
| Memory after dictating | same build | 0% | 0% | 0% |
| | shifted +10% | 100% | 100% | 100% |

Judging each whole twelve-round job with `perf-report` itself agrees: none of the sixteen same-build comparisons has a mark, and every canary comparison is marked slower on release, polish and model load.

What calibration changed on the way:
- The first canary loaded a second model and came out 50–150% slower, far from 30%; the canary now spins for 30% of the time each step took.
- On Windows the second build loaded the model 4–6% faster in every round, which marked 20% of same-build runs better. Git Bash's `ln -s` copies, so each checkout read its own copy of the model; every worker now reads the same file.
- On macOS a build's first starts can take 20–33 s, so two warm-up rounds are discarded.
- CPU time is not calmer than wall time here: ggml's threads spin while they wait, so CPU time grows with wall time. It is reported as its own row rather than as a quieter stand-in.
- Instruction and cycle counts read zero on GitHub's macOS virtual machines, so they are not collected.

## When the report fails

The Performance report fails when a row is ⚠️, when a row had too few paired rounds to judge, or when a system's Measure job sent nothing (a cancelled macOS job, for instance); the comment names what is missing. A worker that fails stops its Measure job rather than leaving a partial comparison. The report is computed in a step without a token; only the last step, which posts the comment, gets one, and it is skipped for pull requests from forks, whose token can't comment, so they get the job summary only. If the two builds pin different speech models, each gets its own model folder instead of the shared one.

## Where the numbers live

- Pull requests: the comment, the job summary, and the `perf-readings-<OS>` artifacts with every raw reading.
- `main`: the Measure jobs run through the release workflow and measure `main` alone; the report's JSON is attached to each nightly release as `performance.json`. It is a record, not a baseline: runners differ too much between jobs for one job's numbers to judge another's.

## Running it yourself

See "Check a change" in [CONTRIBUTING.md](../CONTRIBUTING.md).
