# Pipeline steps register themselves and run by priority

Each pipeline step lives in its own file and registers a factory with `inventory::submit!`. The stage collects every registered factory and runs the steps sorted by their `priority`, so adding a step means adding one file and its `mod` line in the stage's `steps/mod.rs`, and no central list names the steps. The stage folders (`pipeline/audio/steps/` and `pipeline/text/steps/`) are where to look for everything that runs; the recognition stage has one recogniser and no steps. The nightly review registers the same step blocks into its own lists (`pipeline/teacher/text_steps.rs` and `audio_steps.rs`), so its pipeline can change without touching dictation's; a new step is added there too only if the review should run it.

## Considered options

- **An ordered list in one file.** Easiest to read, but every new step edits shared code, and the user wanted the folder, not a list, to be the source of truth.
- **A dependency-injection container crate** (`shaku` and similar). Closest to .NET or Angular, but unusual in Rust and heavier than a list of factories.
- **Effects and worker messages stay a `match`.** They are a closed set where the compiler should refuse a missing handler; `inventory` cannot give that guarantee. Self-registration is only for open sets like steps.

## Consequences

Registration happens when the program loads, so a factory can only hold a function, never a ready-built step; steps are built from the `Services` for each dictation. Two steps with the same priority run in name order.
