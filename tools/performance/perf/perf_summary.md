## Performance for `$commit`

$comparison
A timing is marked (⚠️ worse, 🟢 better) only when it changed by more than ±$noise and by more than twice the spread of each build's own fastest rounds, the 3 fastest rounds of one build all beat the other's (every round, for loading the model on macOS), and all of that held again in as many more rounds measured to confirm it. Counts and error rates are marked when every round of one build beat every round of the other and the difference is more than a small floor, in both sets of rounds, and scenarios when the result held in every round of both builds. Each cell shows this branch's value, with `main`'s and the difference beside it where `main` measured that number the same way on that platform; counts out of a different number of model calls show both without a difference. A timing also shows its spread: how far the slowest of that build's 3 fastest rounds is above the fastest, the runner's own noise that a change must exceed twice. A difference without a mark did not clear its rule: it is not confirmed, which is not the same as no change, since a real change can hide in a noisy runner's spread.
$missing

### 1. Transcription

Speech to raw text, for one recording of $seconds s.

$transcription

### 2. Cleanup

Raw text to the text that gets typed.

$cleanup

### 3. Scenarios

Scenarios passed in each group, by the rules alone and with the language model.

$scenarios
$changes

### Verdict

$verdict
$failures
$json

$models
Scenarios: `tools/performance/perf/scenarios.json`. Cleanup prompt: `packages/core/src/prompts/cleanup.txt`. Each merge to `main` that changes the engine is measured again; every nightly release carries the latest results as `performance.json`.
$run
