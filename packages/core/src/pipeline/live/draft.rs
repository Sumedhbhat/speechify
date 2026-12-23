use super::blocks::join_blocks;
use crate::format;
use crate::job::Job;
use crate::pipeline::compose::{conclude, services, Destination};
use crate::pipeline::recognize::Live;
use crate::pipeline::text::{CleanupResult, Composed, Part, TextContext, ENTER_COMMAND};
use crate::pipeline::DICTATION_CLEANER;
use crate::services::{RewriteCircuit, Services, Vocabulary};
use crate::settings::Settings;
use crate::trace::Trace;
use crate::Result;
use std::sync::Arc;

pub const BLOCK_WORDS: usize = 40;

#[derive(Debug, Default)]
pub struct Draft {
    pub live: Live,
    cleaning: Option<Cleaning>,
    pub(crate) blocks: Vec<(String, Composed)>,
    pub(crate) used: usize,
    pub(crate) whole: bool,
}

#[derive(Debug)]
struct Cleaning {
    job: Job<CleanupResult>,
    block: Waiting,
}

#[derive(Debug)]
struct Waiting {
    raw: String,
    upto: usize,
    context: TextContext,
    vocabulary: Arc<Vocabulary>,
    settings: Arc<Settings>,
}

impl Draft {
    pub fn new(live: Live) -> Draft {
        Draft {
            live,
            ..Draft::default()
        }
    }

    pub fn trace(&self) -> &Trace {
        self.live.trace()
    }

    fn keep(&mut self, raw: String, part: Option<Composed>) {
        self.blocks.extend(part.map(|block| (raw, block)));
    }

    fn written(&self, literal: bool) -> String {
        join_blocks(
            self.blocks
                .iter()
                .map(|(raw, block)| (raw.as_str(), block.text.as_str())),
            literal,
        )
    }

    pub fn clean(&mut self, to: &Destination, (circuit, now_ms): (&mut RewriteCircuit, u64)) -> bool {
        let _trace = self.trace().enter();
        let mut landed = false;
        if let Some(cleaning) = &self.cleaning {
            let Some(answer) = cleaning.job.poll() else { return false };
            let cleaning = self.cleaning.take().expect("a block being cleaned up");
            self.land(cleaning.block, answer, to, (&mut *circuit, now_ms));
            landed = true;
        }
        let rewrite = &to.settings.rewrite;
        let pending = self.live.pieces()[self.used..].join(" ");
        let words = pending.split_whitespace().count();
        let said = self.live.pieces()[..self.used].join(" ").split_whitespace().count();
        let finished = pending.trim_end().ends_with(['.', '?', '!']);
        let command = to.settings.press_enter && ENTER_COMMAND.is_match(&pending);
        if self.used > 0 && format::reaches_back(&pending) {
            self.whole = true;
        }
        if !to.asks_model()
            || self.whole
            || circuit.cooling(now_ms)
            || words < BLOCK_WORDS
            || words + said < rewrite.min_words
            || !finished
            || command
        {
            return landed;
        }
        let before = self.written(to.category.literal());
        let upto = self.live.pieces().len();
        let services = services(to, false, words, said);
        let part = Part::Block { said, last: false };
        let context = TextContext::new(part, &before, to.target, to.category);
        if let Some(model) = to.rewriter.and_then(|rewriter| rewriter.share()) {
            let block = Waiting {
                raw: pending,
                upto,
                context: context.clone(),
                vocabulary: Arc::clone(&services.vocabulary),
                settings: Arc::clone(&services.settings),
            };
            let text = block.raw.clone();
            let job = Job::start(move |_| {
                let services = Services {
                    settings: services.settings,
                    vocabulary: services.vocabulary,
                    rewriter: Some(model.as_ref()),
                    cooling: false,
                };
                Ok(DICTATION_CLEANER.start(&text, context, &services))
            });
            self.cleaning = Some(Cleaning { job, block });
            return landed;
        }
        let cleaned = DICTATION_CLEANER.clean(&pending, context, &services);
        let part = conclude(cleaned, &services.vocabulary, to, (circuit, now_ms), false);
        self.used = upto;
        self.keep(pending, part);
        true
    }

    pub fn cleaning(&self) -> bool {
        self.cleaning.is_some()
    }

    #[tracing::instrument(name = "settle", skip_all)]
    pub(crate) fn settle(&mut self, to: &Destination, circuit: (&mut RewriteCircuit, u64)) {
        if let Some(Cleaning { job, block }) = self.cleaning.take() {
            self.land(block, job.wait(), to, circuit);
        }
    }

    fn land(
        &mut self,
        block: Waiting,
        answer: Result<CleanupResult>,
        to: &Destination,
        circuit: (&mut RewriteCircuit, u64),
    ) {
        let services = Services {
            settings: if answer.is_ok() { Arc::new(to.settings.clone()) } else { block.settings },
            vocabulary: block.vocabulary,
            rewriter: None,
            cooling: false,
        };
        let cleaned = match answer {
            Ok(ran) => DICTATION_CLEANER.finish(ran, to.category, &services),
            Err(lost) => {
                let mut cleaned = DICTATION_CLEANER.clean(&block.raw, block.context, &services);
                if let Some(composed) = cleaned.composed.as_mut() {
                    composed.fallback = Some(lost);
                }
                cleaned.answered = Some(false);
                cleaned
            }
        };
        let part = conclude(cleaned, &services.vocabulary, to, circuit, false);
        self.used = block.upto;
        self.keep(block.raw, part);
    }
}
