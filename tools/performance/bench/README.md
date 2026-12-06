# speechify-bench

Offline evaluation of the engine on recorded clips. It calls `pipeline::run`, `pipeline::compose` and `teacher::review` directly and never starts the desktop app. The Python scripts use only the standard library, except `quiet_report.py`, which needs matplotlib.

Everything it downloads and writes lives under `/workspaces/.cache-speechify/eval` (`$EVAL` below). Run from the repository root:

```bash
export SPEECHIFY_NATIVE_DIR=/path/to/native/lib
EVAL=/workspaces/.cache-speechify/eval

python3 tools/performance/bench/prepare.py        # clips, $EVAL/manifest.json, $EVAL/cases-new.json
cargo build --release -p speechify-bench --locked
BENCH=target/release/speechify-bench
$BENCH download parakeet-tdt-0.6b-v3              # into $EVAL/models
```

## Commands

| Command | What it does |
| --- | --- |
| `download MODEL` | Downloads a catalog model into `$EVAL/models` |
| `student MANIFEST STUDY MODEL baseline\|learned` | Dictates every clip through the pipeline into the study's store, with an empty (`baseline`) or learned vocabulary |
| `teacher MANIFEST STUDY MODEL [history-only]` | Runs the nightly review over the study's history; `history-only` skips the test clips |
| `format CASES OUTPUT [llm] [timeout-seconds]` | Runs the formatter cases (`tools/performance/bench/cases.json`); `llm` adds the language model (default timeout 6 s) |
| `cleanup-study MANIFEST NATIVE_STUDY OUTPUT_DIR` | Replays a study's transcripts through the review with the language model only |
| `history-audit MANIFEST NATIVE_STUDY OUTPUT_DIR` | Replays saved transcripts to compare learning mechanisms on history |
| `cleanup-probe MANIFEST NATIVE_STUDY LEARNED_STUDY OUTPUT` | Rechecks accepted rewrites in both request orders |
| `example-probe STUDY OUTPUT` | Replays one teacher transcription and shows the dictionary and examples it produces |
| `quiet MANIFEST OUTPUT MODEL [no-asr]` | Speech detection and word error rate at several loudness levels |
| `quiet-examples MANIFEST OUTPUT MODEL ID...` | What the speech step keeps on the given clips |
| `quiet-probe MODEL AUDIO OUTPUT` | One recording through the pipeline, at 4x gain, and without trimming |
| `latency MANIFEST OUTPUT MODEL [SECONDS] [COUNT] [MODES]` | Joins clips into recordings of about `SECONDS` (default 60) and measures the wait after the end; `MODES` is a comma-separated list of `whole`, `live`, `pieces` |
| `blocks MANIFEST OUTPUT MODEL [SECONDS] [COUNT]` | Cleanup in blocks while speaking against cleanup of the whole, through the server at `LIVE_LLM_URL` running `LIVE_LLM_MODEL` |

`latency` reads `LIVE_DEVICE`, `LIVE_GAP_MS`, `LIVE_PAUSE_MS`, `LIVE_MIN_PIECE_MS`, `LIVE_SETTLED_MS`, `LIVE_LOOK_EVERY_MS` and `LIVE_MAX_PIECE_MS` to override where pieces end.

Commands that take a study or output resume completed clips when rerun with the same settings and refuse different ones, so use a new directory or file for each experiment.

## Analysis

```bash
python3 tools/performance/bench/analyse.py "$EVAL/STUDY"                       # corpus WER and paired bootstrap
python3 tools/performance/bench/analyse_cleanup.py "$EVAL"                     # formatter and cleanup-only results
python3 tools/performance/bench/analyse_fixes.py history "$EVAL/AUDIT"         # history-audit output
python3 tools/performance/bench/analyse_fixes.py final "$EVAL/STUDY" --original "$EVAL/BASELINE_STUDY"
uv run --with matplotlib python -I tools/performance/bench/quiet_report.py RESULTS.jsonl OUT_DIR MANIFEST.json
```

Each prints a summary and writes it as JSON into the directory it is given (`quiet_report.py` into `OUT_DIR`, with charts).
