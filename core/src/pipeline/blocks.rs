use super::cleanup::{self, Context, Part, Text};
use super::{Composed, Destination, RewriteCircuit};
use crate::format;
use crate::job::Job;
use crate::settings::Cleanup;
use crate::trace::{Detail, Timed};
use regex::Regex;
use std::sync::LazyLock;

/// Words a block must reach before it is cleaned up while the user talks.
/// Shorter blocks give the language model too little to work with.
pub const BLOCK_WORDS: usize = 40;

#[derive(Debug, Default)]
pub struct Blocks {
    /// A block the model is cleaning up on a thread of its own. Dropping
    /// it, as a cancel does, forgets it.
    cleaning: Option<Cleaning>,
    /// Cleaned-up blocks, in order, with the words each was made from.
    pub(super) done: Vec<(String, Composed)>,
    /// How many of the recognised pieces the blocks cover.
    pub(super) used: usize,
    /// A correction may reach into a block already cleaned up, so the whole
    /// dictation is cleaned up at the end after all.
    pub(super) whole: bool,
    spans: Vec<Timed>,
}

#[derive(Debug)]
struct Cleaning {
    job: Job<Text>,
    block: Block,
}

#[derive(Debug)]
struct Block {
    context: Context,
    /// The words the block was made from.
    raw: String,
    /// How many of the pieces the blocks cover once this one is done.
    upto: usize,
}

impl Blocks {
    pub fn take_spans(&mut self) -> Vec<Timed> {
        std::mem::take(&mut self.spans)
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

    pub(super) fn keep(&mut self, raw: String, (composed, asked): (Option<Composed>, Option<Timed>)) {
        if let Some(asked) = asked {
            self.mark(asked);
        }
        self.done.extend(composed.map(|block| (raw, block)));
    }

    /// The text cleaned up so far.
    fn written(&self, literal: bool) -> String {
        join(
            self.done.iter().map(|(raw, block)| (raw.as_str(), block.text.as_str())),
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
    pub fn clean(&mut self, pieces: &[String], to: &Destination, circuit: (&mut RewriteCircuit, u64)) -> bool {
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
        let pending = pieces[self.used..].join(" ");
        let words = pending.split_whitespace().count();
        // Until the dictation is long enough for the model, the rules would
        // do the block; better to wait and let the model see it.
        let said = pieces[..self.used].join(" ").split_whitespace().count();
        let finished = pending.trim_end().ends_with(['.', '?', '!']);
        // "Press enter" only counts at the very end, which is not known yet.
        let command = to.settings.press_enter && cleanup::PRESS_ENTER.is_match(&pending);
        if self.used > 0 && format::reaches_back(&pending) {
            self.whole = true;
        }
        if !modelled
            || self.whole
            || circuit.cooling(now_ms)
            || words < BLOCK_WORDS
            || words + said < rewrite.min_words
            || !finished
            || command
        {
            return landed;
        }
        let mut context = to.context(true);
        context.part = Part::Block {
            before: self.written(to.category.literal()),
            said,
            last: false,
        };
        let upto = pieces.len();
        let rewriter = to.rewriter.expect("a model is on");
        if let Some(shared) = rewriter.share() {
            let (raw, inside) = (pending.clone(), context.clone());
            let job = Job::start(move |_| Ok(super::clean_text(&raw, &inside, Some(&*shared), false)));
            self.cleaning = Some(Cleaning {
                job,
                block: Block {
                    context,
                    raw: pending,
                    upto,
                },
            });
            return landed;
        }
        let text = super::clean_text(&pending, &context, Some(rewriter), false);
        self.used = upto;
        let composed = super::settle(text, &context, to.store, (circuit, now_ms));
        self.keep(pending, composed);
        true
    }

    /// Whether a block is with the model.
    pub fn cleaning(&self) -> bool {
        self.cleaning.is_some()
    }

    /// Waits for the block being cleaned up, if there is one.
    pub(super) fn settle(&mut self, to: &Destination, circuit: (&mut RewriteCircuit, u64)) {
        if let Some(Cleaning { job, block }) = self.cleaning.take() {
            self.land(block, job.wait(), to, circuit);
        }
    }

    fn land(
        &mut self,
        block: Block,
        answer: crate::Result<Text>,
        to: &Destination,
        circuit: (&mut RewriteCircuit, u64),
    ) {
        let Block { context, raw, upto } = block;
        let text = answer.unwrap_or_else(|lost| {
            let mut text = super::clean_text(&raw, &context, None, false);
            text.fallback = Some(lost);
            text.model_ok = Some(false);
            text
        });
        self.used = upto;
        let composed = super::settle(text, &context, to.store, circuit);
        self.keep(raw, composed);
    }
}

/// Joins blocks of text, each given with the words it was made from. A
/// numbered or bulleted line starts on a line of its own, and so does
/// whatever follows one. A block whose words began with a spoken "new line"
/// or "new paragraph" starts on a new line or paragraph: the formatter
/// trims the break from the start of a block. Code and terminals take
/// those words literally, so `literal` joins with spaces.
pub(super) fn join<'a>(blocks: impl Iterator<Item = (&'a str, &'a str)>, literal: bool) -> String {
    static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+\.|-) ").unwrap());
    let mut out = String::new();
    for (raw, block) in blocks.filter(|(_, block)| !block.is_empty()) {
        if !out.is_empty() {
            let previous = out.lines().last().unwrap_or_default();
            let between = match (literal, format::leading_break(raw)) {
                (true, _) => " ",
                (false, Some(spoken)) => spoken,
                (false, None) if ITEM.is_match(block) || ITEM.is_match(previous) => "\n",
                (false, None) => " ",
            };
            out.push_str(between);
        }
        out.push_str(block);
    }
    out
}
