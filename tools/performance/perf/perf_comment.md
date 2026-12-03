## Performance for `$commit`

$comparison
Changes within ±$noise are treated as noise, so only larger ones are marked (⚠️ worse, 🟢 better), and only when every round of one build beat every round of the other. A larger change whose rounds overlap is shown as ~, without a figure: the runner was too noisy to tell it apart from noise.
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
