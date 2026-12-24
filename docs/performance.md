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

Instruction counts (`proc_pid_rusage` on macOS) are collected when the system offers them; GitHub's macOS virtual machines report zero, so the row doesn't appear there.

## How two builds are compared

1. The Measure job builds this branch and the base branch on the same runner. The base build gets this branch's `tests/` folders, so both are driven by the same harness, and every worker reads the same model file (`SPEECHIFY_TEST_MODELS`); if the base doesn't compile with the harness, only this branch is reported.
2. Each build runs as its own long-lived worker process. Two warm-up rounds are thrown away, then ten rounds follow. In every round both workers start afresh, dictate one throw-away clip, then the eight clips, taking turns clip by clip in A B B A order, and finally load the model three times and report their memory.
3. Each clip gives a paired ratio, head over base. A round's change is the mean of its log ratios. The estimate is the median of the rounds' changes.
4. A 95% interval comes from a bootstrap that resamples whole rounds (10,000 times, fixed seed, so the report is reproducible).
5. A row is marked only when the whole interval lies beyond ±5% and the difference is larger than a small floor (20 ms, 5 ms for the polish step, 5 MB).

Pairing clip by clip is what makes macOS usable: its runners drift by hundreds of milliseconds within a job, but two builds measured a few seconds apart drift together, so the ratio cancels most of it.

## How it was validated

`perf-calibrate.yml` runs three builds side by side in the same way: this commit, a second build of the same commit from another folder, and a canary with `tests/perf/canary.patch` applied, which spins for an extra 30% of the time spent in every model feed, finish, model load and language model call. Rates come from resampling ten of the twelve rounds of each job many times and judging each sample with the same rule.

RESULTS

## Where the numbers live

- Pull requests: the comment, the job summary, and the `perf-readings-<OS>` artifacts with every raw reading.
- `main`: the Measure jobs run through the release workflow and measure `main` alone; the report's JSON is attached to each nightly release as `performance.json`. It is a record, not a baseline: runners differ too much between jobs for one job's numbers to judge another's.

## Running it yourself

See "Check a change" in [CONTRIBUTING.md](../CONTRIBUTING.md).
