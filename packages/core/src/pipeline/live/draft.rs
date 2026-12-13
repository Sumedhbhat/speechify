use super::blocks::join_blocks;
use crate::context::Category;
use crate::format;
use crate::job::Job;
use crate::pipeline::compose::{conclude, services, Destination};
use crate::pipeline::recognize::Live;
use crate::pipeline::text::steps::press_enter::PRESS_ENTER;
use crate::pipeline::text::{clean_part, clean_until_rewritten, dictation_steps, Cleaned, Composed, Part, Ran, Where};
use crate::services::{RewriteCircuit, Services, SharedServices, Vocabulary};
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
    job: Job<Ran>,
    block: Waiting,
}

#[derive(Debug)]
struct Waiting {
    raw: String,
    upto: usize,
    said: usize,
    before: String,
    vocabulary: Arc<Vocabulary>,
    settings: Arc<Settings>,
    category: Category,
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
        if let Some(cleaning) = &mut self.cleaning {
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
        let command = to.settings.press_enter && PRESS_ENTER.is_match(&pending);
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
        if let Some(owned) = services.shared() {
            self.start(pending, upto, said, before, to, owned);
            return landed;
        }
        let at = Where {
            part: Part::Block { said, last: false },
            before: &before,
            target: to.target,
            category: to.category,
        };
        let cleaned = clean_part(&pending, &at, dictation_steps(), &services);
        let part = conclude(cleaned, &services.vocabulary, to, (circuit, now_ms), false);
        self.used = upto;
        self.keep(pending, part);
        true
    }

    fn start(
        &mut self,
        raw: String,
        upto: usize,
        said: usize,
        before: String,
        to: &Destination,
        owned: SharedServices,
    ) {
        let vocabulary = Arc::clone(&owned.vocabulary);
        let settings = Arc::clone(&owned.settings);
        let (target, category) = (to.target.clone(), to.category);
        let (text, written) = (raw.clone(), before.clone());
        let job = Job::start(move |_| {
            let at = Where {
                part: Part::Block { said, last: false },
                before: &written,
                target: &target,
                category,
            };
            Ok(clean_until_rewritten(&text, &at, dictation_steps(), &owned.reach()))
        });
        self.cleaning = Some(Cleaning {
            job,
            block: Waiting {
                raw,
                upto,
                said,
                before,
                vocabulary,
                settings,
                category,
            },
        });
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

    fn land(&mut self, block: Waiting, answer: Result<Ran>, to: &Destination, circuit: (&mut RewriteCircuit, u64)) {
        let cleaned = match answer {
            Ok(Ran::Finished(cleaned)) => cleaned,
            Ok(Ran::Rewritten(rewritten)) => rewritten.finish(to.category, dictation_steps(), &landing(&block, to)),
            Err(lost) => without_model(&block, to, lost),
        };
        let part = conclude(cleaned, &block.vocabulary, to, circuit, false);
        self.used = block.upto;
        self.keep(block.raw, part);
    }
}

fn landing(cleaning: &Waiting, to: &Destination) -> Services<'static> {
    Services {
        settings: Arc::new(to.settings.clone()),
        vocabulary: Arc::clone(&cleaning.vocabulary),
        language_model: None,
    }
}

fn without_model(cleaning: &Waiting, to: &Destination, lost: String) -> Cleaned {
    let services = Services {
        settings: Arc::clone(&cleaning.settings),
        vocabulary: Arc::clone(&cleaning.vocabulary),
        language_model: None,
    };
    let at = Where {
        part: Part::Block {
            said: cleaning.said,
            last: false,
        },
        before: &cleaning.before,
        target: to.target,
        category: cleaning.category,
    };
    let mut cleaned = clean_part(&cleaning.raw, &at, dictation_steps(), &services);
    if let Some(composed) = cleaned.composed.as_mut() {
        composed.fallback = Some(lost);
    }
    cleaned.answered = Some(false);
    cleaned
}
