## Performance for `$commit`

$comparison
A change is shown (⚠️ worse, 🟢 better) only when it is beyond ±$noise and beyond twice the spread of each build's own fastest rounds, the rounds of one build all beat the other's (for timings, the 3 fastest, except loading the model on macOS), and all of that holds again in as many more rounds measured to confirm it. Anything else is the runner's noise, not the code, so only the value is shown.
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
