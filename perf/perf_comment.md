## Performance for `$commit`

$comparison
Timings come from shared GitHub runners: changes within ±$noise are usually noise, so only larger ones are marked (⚠️ worse, 🟢 better).
$missing

Each section is one hook of the pipeline, measured on its own.

### 1. speech

Speech to speech: the voice gate over one recording of $padded s, with room noise before and after the speech.

$speech

### 2. transcribe

Speech to raw text, for one recording of $seconds s, with nothing on the speech hook.

$transcribe

### 3. cleanup

Raw text to the text that gets typed: the `rules` service, then the `model` service.

$cleanup

### 4. Scenarios

Scenarios passed in each group, by the `rules` service alone and with the `model` service.

$scenarios
$changes

### Verdict

$verdict
$failures
$json

$models
Scenarios: `perf/scenarios.json`. Cleanup prompt: `core/src/prompts/cleanup.txt`. Each merge to `main` that changes the engine is measured again; every nightly release carries the latest results as `performance.json`.
$run
