//! One dictation from audio to text: trim, recognise, clean up, record.

use crate::asr::{Hint, Recognizer};
use crate::context::{categorize, Category, Target};
use crate::format::{self, Edits, Options};
use crate::job::Job;
use crate::live::Live;
use crate::llm::{cleanup_prompt, command_prompt, vet_cleanup_after, vet_command, Brief, Rewriter};
use crate::settings::{Cleanup, Settings, Style};
use crate::store::{Clock, Dictation, Store};
use crate::trace::{self, Detail, ModelTime, Stage, Timed};
use crate::{audio, Result};
use regex::Regex;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

static PRESS_ENTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(^|[\s,.;:]+)press enter[\s.!]*$").unwrap());

pub struct Request<'a> {
    /// 16 kHz mono recording, untrimmed.
    pub audio: &'a [f32],
    pub target: Target,
    /// Command Mode: the speech is an instruction for `selection`.
    pub command: bool,
    pub selection: &'a str,
    pub clock: Clock,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Text to paste, the record to save, and whether to press Enter after.
    Text {
        paste: String,
        record: Box<Dictation>,
        press_enter: bool,
    },
    /// The recording had no speech in it: probably a muted microphone.
    Silent,
    /// Something was heard but it amounted to nothing (noise, fillers).
    Nothing,
}

/// The cleaned-up form of something that was heard.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Composed {
    pub text: String,
    pub rewritten: bool,
    pub fixes: u32,
    pub press_enter: bool,
    pub rewrite_ms: u32,
    /// Why the language model was not used, if it was meant to be.
    pub fallback: Option<String>,
    /// For a block: the dictionary entries and snippets it used, as (is a
    /// snippet, row id), counted only once the whole dictation is done, so a
    /// cancelled one counts nothing.
    pub fired: Vec<(bool, i64)>,
}

/// Back off after two failed rewrites. The controller supplies monotonic time;
/// rules remain available immediately while the language model cools down.
#[derive(Debug, Default)]
pub struct RewriteCircuit {
    failures: u32,
    pub retry_at_ms: u64,
}

impl RewriteCircuit {
    pub fn failures(&self) -> u32 {
        self.failures
    }

    pub fn cooling(&self, now_ms: u64) -> bool {
        now_ms < self.retry_at_ms
    }

    fn record(&mut self, now_ms: u64, success: bool) {
        if success {
            self.failures = 0;
            self.retry_at_ms = 0;
        } else {
            self.failures = self.failures.saturating_add(1);
            if self.failures >= 2 {
                self.retry_at_ms = now_ms.saturating_add(60_000);
            }
        }
    }
}

/// Turns recognised words into the text to type. `None` means nothing was said.
pub fn compose(
    raw: &str,
    target: &Target,
    category: Category,
    settings: &Settings,
    store: &Store,
    rewriter: Option<&dyn Rewriter>,
) -> Option<Composed> {
    compose_guarded(
        raw,
        target,
        category,
        settings,
        store,
        rewriter,
        (&mut RewriteCircuit::default(), 0),
    )
}

/// Composition with a persistent rewrite breaker and injected monotonic time.
pub fn compose_guarded(
    raw: &str,
    target: &Target,
    category: Category,
    settings: &Settings,
    store: &Store,
    rewriter: Option<&dyn Rewriter>,
    circuit: (&mut RewriteCircuit, u64),
) -> Option<Composed> {
    let to = Destination {
        target,
        category,
        settings,
        store,
        rewriter,
    };
    compose_part(raw, &to, circuit, Part::Whole).0
}

/// Where composed text is going and with what.
pub struct Destination<'a> {
    pub target: &'a Target,
    pub category: Category,
    pub settings: &'a Settings,
    pub store: &'a Store,
    pub rewriter: Option<&'a dyn Rewriter>,
}

/// Which part of a dictation is being composed.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part<'a> {
    /// All of it at once.
    Whole,
    /// A block that `before` precedes. Blocks get formal punctuation here;
    /// the real style is applied once to the joined text, so that a style
    /// that drops a closing full stop does not drop one in the middle.
    /// Only the last block can end in "press enter". `said` counts the
    /// words spoken before it, for the model's minimum length.
    Block { before: &'a str, said: usize, last: bool },
}

type Composing = (Option<Composed>, Option<Timed>);

fn compose_part(raw: &str, to: &Destination, circuit: (&mut RewriteCircuit, u64), part: Part) -> Composing {
    match prepare(raw, to, (&*circuit.0, circuit.1), part) {
        Ok(asking) => ask_now(asking, to, circuit),
        Err(done) => (done, None),
    }
}

/// Asks the model and waits for its answer.
fn ask_now(asking: Asking, to: &Destination, circuit: (&mut RewriteCircuit, u64)) -> Composing {
    let rewriter = to.rewriter.expect("only a model is asked");
    let started = Instant::now();
    let answer = rewriter.rewrite_timed(&asking.system, &asking.user);
    conclude(asking, (answer, started, started.elapsed()), to, circuit)
}

/// How far `prepare` got: a question for the model, or, as the error, the
/// text finished without it.
type Step = std::result::Result<Asking, Option<Composed>>;

/// A cleanup waiting for the language model's answer.
#[derive(Debug)]
struct Asking {
    out: Composed,
    heard: String,
    whole: bool,
    before: String,
    by_rules: format::Formatted,
    /// The rules `by_rules` was made with: the dictionary may change
    /// while the model thinks, and its hits are counted by position.
    rules: crate::store::Rules,
    system: String,
    user: String,
}

/// The formatter's options for a part of a dictation.
fn options<'a>(to: &Destination, rules: &'a crate::store::Rules, whole: bool) -> Options<'a> {
    let settings = to.settings;
    Options {
        style: if whole { to.category.style(&settings.styles) } else { Style::Formal },
        spelling: settings.spelling,
        numbers: settings.numbers,
        replacements: &rules.replacements,
        literal: to.category.literal(),
    }
}

/// Hits are recorded now for a whole dictation, at the end for a block.
fn hits(out: &mut Composed, to: &Destination, rules: &crate::store::Rules, fired: &[usize], whole: bool) {
    if whole {
        let _ = to.store.record_hits(rules, fired);
    } else {
        out.fired = rules.origins_of(fired);
    }
}

/// Does everything the language model is not needed for, and says what to
/// ask it if it is.
fn prepare(raw: &str, to: &Destination, (circuit, now_ms): (&RewriteCircuit, u64), part: Part) -> Step {
    let Destination {
        target,
        category,
        settings,
        store,
        rewriter,
    } = *to;
    let (before, said, last) = match part {
        Part::Whole => ("", 0, true),
        Part::Block { before, said, last } => (before, said, last),
    };
    let whole = part == Part::Whole;
    let mut out = Composed::default();
    let mut heard = raw.trim().to_string();
    if last && settings.press_enter && PRESS_ENTER.is_match(&heard) {
        heard = PRESS_ENTER.replace(&heard, "").trim().to_string();
        out.press_enter = true;
    }
    if heard.is_empty() {
        // "Press enter" alone still presses Enter.
        return Err(out.press_enter.then_some(out));
    }
    let rules = store.replacement_rules();
    if settings.rewrite.level == Cleanup::None {
        // Raw mode still honours the user's own dictionary and snippets.
        let (text, fired) = format::apply_replacements(&heard, &rules.replacements);
        hits(&mut out, to, &rules, &fired, whole);
        out.fixes = fired.len() as u32;
        out.text = text;
        return Err(Some(out));
    }
    let spoken = heard.split_whitespace().count() + said;
    let mut restarts = Edits::default();
    if !category.literal() {
        heard = format::repair_restarts(&heard, &mut restarts);
    }
    let mut by_rules = format::format(&heard, &options(to, &rules, whole));
    by_rules.edits.backtracks += restarts.backtracks;
    // A block counts the words before it: the threshold is for the dictation.
    let long_enough = spoken >= settings.rewrite.min_words;
    if settings.rewrite.enabled && long_enough && rewriter.is_some() {
        if circuit.cooling(now_ms) {
            out.text = by_rules.text;
            out.fixes = by_rules.edits.total();
            out.fallback = Some("Language model temporarily skipped after repeated rewrite failures".into());
            hits(&mut out, to, &rules, &by_rules.fired, whole);
            return Err((!out.text.is_empty() || out.press_enter).then_some(out));
        }
        let vocabulary = store.vocabulary();
        let examples = store.examples(category, 3);
        let brief = Brief {
            level: settings.rewrite.level,
            style: category.style(&settings.styles),
            category,
            spelling: settings.spelling,
            numbers: settings.numbers,
            target,
            vocabulary: &vocabulary,
            examples: &examples,
            before,
        };
        let (system, user) = cleanup_prompt(&heard, &brief);
        return Ok(Asking {
            out,
            heard,
            whole,
            before: before.to_string(),
            by_rules,
            rules,
            system,
            user,
        });
    }
    hits(&mut out, to, &rules, &by_rules.fired, whole);
    out.fixes = by_rules.edits.total();
    out.text = by_rules.text;
    Err((!out.text.is_empty() || out.press_enter).then_some(out))
}

/// Finishes a cleanup with the language model's answer.
fn conclude(
    asking: Asking,
    (answer, start, took): Answered,
    to: &Destination,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
) -> Composing {
    let Asking {
        mut out,
        heard,
        whole,
        before,
        by_rules,
        rules,
        ..
    } = asking;
    let options = options(to, &rules, whole);
    out.rewrite_ms = took.as_millis() as u32;
    let model = answer.as_ref().ok().map(|(_, time)| *time);
    let asked = Some(Timed {
        stage: Stage::Model,
        start,
        took,
        detail: Detail {
            words: trace::words(&heard),
            model,
            ..Detail::default()
        },
    });
    let vetted = answer.map(|(text, _)| vet_cleanup_after(&heard, &text, &before));
    circuit.record(now_ms, matches!(vetted, Ok(Some(_))));
    let mut result = by_rules.clone();
    match vetted {
        Ok(Some(text)) if text.is_empty() => return (None, asked),
        Ok(Some(text)) => {
            // The model did the rewriting; the rule pass's count is the best
            // estimate of how much it fixed.
            result = format::finish(
                &text,
                &options,
                Edits {
                    replacements: 0,
                    spellings: 0,
                    ..by_rules.edits
                },
            );
            out.rewritten = true;
        }
        Ok(None) => {
            out.fallback = Some(
                "The language model's answer did not look like a cleanup, so the built-in formatter was used".into(),
            )
        }
        Err(error) => out.fallback = Some(error),
    }
    hits(&mut out, to, &rules, &result.fired, whole);
    out.fixes = result.edits.total();
    out.text = result.text;
    ((!out.text.is_empty() || out.press_enter).then_some(out), asked)
}

/// What is pasted: a trailing space lets the next dictation continue the
/// line, except in code and terminals where it would be typed literally.
fn paste_form(text: &str, category: Category) -> String {
    if text.is_empty() || category.literal() || text.contains('\n') {
        text.to_string()
    } else {
        format!("{text} ")
    }
}

/// Cleans up the rest of a dictation after the blocks cleaned up while it
/// was spoken, and joins them, in the destination's style.
fn finish_blocks(
    blocks: Vec<(String, Composed)>,
    rest: &[String],
    to: &Destination,
    circuit: (&mut RewriteCircuit, u64),
) -> Composing {
    let literal = to.category.literal();
    let before = join_blocks(
        blocks.iter().map(|(raw, block)| (raw.as_str(), block.text.as_str())),
        literal,
    );
    let rest = rest.join(" ");
    let (last, asked) = compose_part(
        &rest,
        to,
        circuit,
        Part::Block {
            before: &before,
            said: blocks.iter().map(|(raw, _)| raw.split_whitespace().count()).sum(),
            last: true,
        },
    );
    let mut out = last.clone().unwrap_or_default();
    let all: Vec<(&str, &Composed)> = blocks
        .iter()
        .map(|(raw, block)| (raw.as_str(), block))
        .chain(last.as_ref().map(|block| (rest.as_str(), block)))
        .collect();
    let joined = join_blocks(all.iter().map(|(raw, block)| (*raw, block.text.as_str())), literal);
    // The dictation is done: now the dictionary and snippets it used count.
    let fired: Vec<(bool, i64)> = all.iter().flat_map(|(_, block)| block.fired.iter().copied()).collect();
    let _ = to.store.record_origin_hits(&fired);
    out.fired.clear();
    out.text = if to.category.literal() {
        joined
    } else {
        format::apply_style(&joined, to.category.style(&to.settings.styles))
    };
    out.rewritten = all.iter().any(|(_, block)| block.rewritten);
    out.fixes = all.iter().map(|(_, block)| block.fixes).sum();
    out.fallback = all.iter().rev().find_map(|(_, block)| block.fallback.clone());
    ((!out.text.is_empty() || out.press_enter).then_some(out), asked)
}

pub fn run(
    request: &Request,
    settings: &Settings,
    store: &Store,
    recognizer: &mut dyn Recognizer,
    rewriter: Option<&dyn Rewriter>,
) -> Result<Outcome> {
    run_guarded(
        request,
        settings,
        store,
        recognizer,
        rewriter,
        (&mut RewriteCircuit::default(), 0),
    )
}

/// Runs a dictation with the controller's persistent rewrite circuit.
pub fn run_guarded(
    request: &Request,
    settings: &Settings,
    store: &Store,
    recognizer: &mut dyn Recognizer,
    rewriter: Option<&dyn Rewriter>,
    circuit: (&mut RewriteCircuit, u64),
) -> Result<Outcome> {
    run_live(
        request,
        &mut Draft::default(),
        settings,
        store,
        recognizer,
        rewriter,
        circuit,
    )
}

/// Words a block must reach before it is cleaned up while the user talks.
/// Shorter blocks give the language model too little to work with.
pub const BLOCK_WORDS: usize = 40;

/// A dictation in progress: recognised piece by piece as it is spoken, and,
/// when the language model is on, cleaned up in blocks of whole sentences.
/// When the user stops, only the last block is left to clean up, so the wait
/// after a long dictation is no longer than after a short one.
#[derive(Debug, Default)]
pub struct Draft {
    pub live: Live,
    /// A block the model is cleaning up on a thread of its own. Dropping
    /// it, as a cancel does, forgets it.
    cleaning: Option<Cleaning>,
    /// Cleaned-up blocks, in order, with the words each was made from.
    blocks: Vec<(String, Composed)>,
    /// How many of `live`'s pieces the blocks cover.
    used: usize,
    /// A correction may reach into a block already cleaned up, so the whole
    /// dictation is cleaned up at the end after all.
    whole: bool,
    pub released: Option<Instant>,
    spans: Vec<Timed>,
}

/// The model's answer for a block, when it was asked and how long it took.
type Answered = (Result<(String, ModelTime)>, Instant, Duration);

#[derive(Debug)]
struct Cleaning {
    job: Job<Answered>,
    block: Waiting,
}

/// A block waiting for the model.
#[derive(Debug)]
struct Waiting {
    asking: Asking,
    /// The words the block was made from.
    raw: String,
    /// How many of the pieces the blocks cover once this one is done.
    upto: usize,
}

impl Draft {
    pub fn new(live: Live) -> Draft {
        Draft {
            live,
            ..Draft::default()
        }
    }

    pub fn trace(&mut self, fallback: Instant) -> Vec<trace::Span> {
        let mut spans = std::mem::take(&mut self.spans);
        spans.extend(self.live.take_spans());
        trace::spans(&spans, self.released.unwrap_or(fallback))
    }

    pub fn mark(&mut self, timed: Timed) {
        let chunk = self.spans.iter().filter(|span| span.stage == timed.stage).count() as u32;
        self.spans.push(Timed {
            detail: Detail {
                chunk: Some(chunk),
                ..timed.detail
            },
            ..timed
        });
    }

    fn keep(&mut self, raw: String, (composed, asked): Composing) {
        if let Some(asked) = asked {
            self.mark(asked);
        }
        self.blocks.extend(composed.map(|block| (raw, block)));
    }

    /// The text cleaned up so far.
    fn written(&self, literal: bool) -> String {
        join_blocks(
            self.blocks
                .iter()
                .map(|(raw, block)| (raw.as_str(), block.text.as_str())),
            literal,
        )
    }

    /// Cleans up the sentences recognised since the last block, if there are
    /// enough of them and they end a sentence. Only worth doing when the
    /// language model would be used: the rules alone take no time at the end.
    /// Returns whether a block was cleaned up.
    ///
    /// A model that can be shared cleans the block up on a thread of its
    /// own; a later call collects it, and returns true then.
    pub fn clean(&mut self, to: &Destination, circuit: (&mut RewriteCircuit, u64)) -> bool {
        let (circuit, now_ms) = circuit;
        let mut landed = false;
        if let Some(cleaning) = &self.cleaning {
            let Some(answer) = cleaning.job.poll() else { return false };
            let cleaning = self.cleaning.take().expect("a block being cleaned up");
            self.land(cleaning.block, answer, to, (&mut *circuit, now_ms));
            landed = true;
        }
        let rewrite = &to.settings.rewrite;
        let modelled = rewrite.enabled && rewrite.level != Cleanup::None && to.rewriter.is_some();
        let pending = self.live.pieces()[self.used..].join(" ");
        let words = pending.split_whitespace().count();
        // Until the dictation is long enough for the model, the rules would
        // do the block; better to wait and let the model see it.
        let said = self.live.pieces()[..self.used].join(" ").split_whitespace().count();
        let so_far = words + said;
        let finished = pending.trim_end().ends_with(['.', '?', '!']);
        // "Press enter" only counts at the very end, which is not known yet.
        let command = to.settings.press_enter && PRESS_ENTER.is_match(&pending);
        if self.used > 0 && format::reaches_back(&pending) {
            self.whole = true;
        }
        if !modelled
            || self.whole
            || circuit.cooling(now_ms)
            || words < BLOCK_WORDS
            || so_far < rewrite.min_words
            || !finished
            || command
        {
            return landed;
        }
        let before = self.written(to.category.literal());
        let part = Part::Block {
            before: &before,
            said,
            last: false,
        };
        let upto = self.live.pieces().len();
        // The model is on, so a block always has a question for it.
        let asking = prepare(&pending, to, (&*circuit, now_ms), part).expect("a question for the model");
        let composed = match to.rewriter.and_then(|rewriter| rewriter.share()) {
            Some(rewriter) => {
                let (system, user) = (asking.system.clone(), asking.user.clone());
                let job = Job::start(move |_| {
                    let started = Instant::now();
                    let answer = rewriter.rewrite_timed(&system, &user);
                    Ok((answer, started, started.elapsed()))
                });
                self.cleaning = Some(Cleaning {
                    job,
                    block: Waiting {
                        asking,
                        raw: pending,
                        upto,
                    },
                });
                return landed;
            }
            None => ask_now(asking, to, (circuit, now_ms)),
        };
        self.used = upto;
        // Pure filler comes back as nothing, which leaves nothing to type.
        self.keep(pending, composed);
        true
    }

    /// Whether a block is with the model.
    pub fn cleaning(&self) -> bool {
        self.cleaning.is_some()
    }

    /// Waits for the block being cleaned up, if there is one.
    fn settle(&mut self, to: &Destination, circuit: (&mut RewriteCircuit, u64)) {
        if let Some(Cleaning { job, block }) = self.cleaning.take() {
            self.land(block, job.wait(), to, circuit);
        }
    }

    fn land(
        &mut self,
        block: Waiting,
        answer: Result<Answered>,
        to: &Destination,
        circuit: (&mut RewriteCircuit, u64),
    ) {
        let answer = answer.unwrap_or_else(|lost| (Err(lost), Instant::now(), Duration::ZERO));
        let composed = conclude(block.asking, answer, to, circuit);
        self.used = block.upto;
        self.keep(block.raw, composed);
    }
}

/// Joins blocks of text, each given with the words it was made from. A
/// numbered or bulleted line starts on a line of its own, and so does
/// whatever follows one. A block whose words began with a spoken "new line"
/// or "new paragraph" starts on a new line or paragraph: the formatter
/// trims the break from the start of a block. Code and terminals take
/// those words literally, so `literal` joins with spaces.
fn join_blocks<'a>(blocks: impl Iterator<Item = (&'a str, &'a str)>, literal: bool) -> String {
    static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+\.|-) ").unwrap());
    let mut out = String::new();
    for (raw, block) in blocks.filter(|(_, block)| !block.is_empty()) {
        if !out.is_empty() {
            let previous = out.lines().last().unwrap_or_default();
            let spoken = if literal { None } else { format::leading_break(raw) };
            out.push_str(spoken.unwrap_or(if ITEM.is_match(block) || ITEM.is_match(previous) { "\n" } else { " " }));
        }
        out.push_str(block);
    }
    out
}

/// Finishes a dictation whose start `draft` may already have recognised,
/// and partly cleaned up, while it was being recorded. The draft is used up,
/// but its recogniser timing can still be read afterwards.
pub fn run_live(
    request: &Request,
    draft: &mut Draft,
    settings: &Settings,
    store: &Store,
    recognizer: &mut dyn Recognizer,
    rewriter: Option<&dyn Rewriter>,
    circuit: (&mut RewriteCircuit, u64),
) -> Result<Outcome> {
    let started = Instant::now();
    let vocabulary = store.vocabulary();
    let hint = Hint {
        language: &settings.speech.language,
        vocabulary: &vocabulary,
        previous: "",
    };
    let (circuit, now_ms) = circuit;
    let finished = draft.live.finish(request.audio, recognizer, &hint);
    draft.mark(Timed::since(Stage::Speech, started));
    let Some(heard) = finished? else { return Ok(Outcome::Silent) };
    let raw = heard.raw;
    let asr_ms = started.elapsed().as_millis() as u32;
    if raw.is_empty() {
        return Ok(Outcome::Nothing);
    }
    let category = categorize(&request.target, &store.rules());
    let mut record = Dictation {
        created_at: request.clock.now,
        offset_min: request.clock.offset_min,
        app: request.target.app.clone(),
        process: request.target.process.clone(),
        title: request.target.title.clone(),
        category,
        command: request.command,
        duration_ms: (request.audio.len() as u64 * 1000 / audio::RATE as u64) as u32,
        speech_ms: heard.speech_ms as u32,
        raw: raw.clone(),
        heard: heard.heard,
        speech_model: recognizer.name().to_string(),
        asr_ms,
        ..Dictation::default()
    };
    let mut press_enter = false;
    if request.command {
        let rewriter = rewriter.ok_or("Command Mode needs the language model. Turn it on in Settings.")?;
        let (system, user) = command_prompt(request.selection, &raw, &vocabulary);
        let asked = Instant::now();
        let answered = rewriter.rewrite_timed(&system, &user);
        let call = Timed::since(Stage::Model, asked).with(Detail {
            words: trace::words(&raw),
            model: answered.as_ref().ok().map(|(_, model)| *model),
            ..Detail::default()
        });
        draft.mark(call);
        draft.mark(Timed::since(Stage::Cleanup, asked));
        let (answer, _) = answered?;
        record.rewrite_ms = asked.elapsed().as_millis() as u32;
        record.text = vet_command(&answer).ok_or("The language model returned nothing for that command")?;
        record.rewritten = true;
    } else {
        let to = Destination {
            target: &request.target,
            category,
            settings,
            store,
            rewriter,
        };
        // A block still with the model was started while the user spoke.
        if draft.cleaning() {
            let waited = Instant::now();
            draft.settle(&to, (&mut *circuit, now_ms));
            draft.mark(Timed::since(Stage::Settle, waited));
        }
        let cleaning = Instant::now();
        let blocks = std::mem::take(&mut draft.blocks);
        let (used, whole) = (draft.used, draft.whole);
        let rest = &heard.parts[used.min(heard.parts.len())..];
        // Blocks that came to nothing still used their words. A correction
        // that may undo part of a cleaned-up block means starting over, and
        // so do blocks whose words the recogniser later heard differently.
        let composed = if used == 0 || whole || heard.revised || format::reaches_back(&rest.join(" ")) {
            compose_part(&raw, &to, (circuit, now_ms), Part::Whole)
        } else {
            finish_blocks(blocks, rest, &to, (circuit, now_ms))
        };
        let (composed, asked) = composed;
        if let Some(asked) = asked {
            draft.mark(asked);
        }
        draft.mark(Timed::since(Stage::Cleanup, cleaning));
        let Some(composed) = composed else {
            return Ok(Outcome::Nothing);
        };
        record.text = composed.text;
        record.rewritten = composed.rewritten;
        record.rewrite_ms = composed.rewrite_ms;
        record.fixes = composed.fixes;
        press_enter = composed.press_enter;
    }
    if record.rewritten {
        record.rewrite_model = rewriter.map(|r| r.model().to_string()).unwrap_or_default();
    }
    record.words = record.text.split_whitespace().count() as u32;
    record.total_ms = started.elapsed().as_millis() as u32;
    record.trace = draft.trace(started);
    let paste = if request.command { record.text.clone() } else { paste_form(&record.text, category) };
    Ok(Outcome::Text {
        paste,
        record: Box::new(record),
        press_enter,
    })
}

#[cfg(test)]
#[path = "../tests/unit/pipeline.rs"]
mod tests;
