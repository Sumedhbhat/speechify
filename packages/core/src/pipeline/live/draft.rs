use super::blocks::join_blocks;
use crate::context::Category;
use crate::format;
use crate::job::Job;
use crate::pipeline::compose::{conclude, services, CleanedPart, Destination};
use crate::pipeline::recognize::Live;
use crate::pipeline::record::{self, StepRun};
use crate::pipeline::text::steps::press_enter::PRESS_ENTER;
use crate::pipeline::text::{clean_part, clean_until_rewritten, dictation_steps, Cleaned, Composed, Part, Ran, Where};
use crate::services::{RewriteCircuit, Services, SharedServices, Vocabulary};
use crate::settings::Settings;
use crate::trace::{self, Detail, Stage, StepSpan, Timed};
use crate::Result;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const BLOCK_WORDS: usize = 40;

#[derive(Debug, Default)]
pub struct Draft {
    pub live: Live,
    cleaning: Option<Cleaning>,
    pub(crate) blocks: Vec<(String, Composed)>,
    pub(crate) used: usize,
    pub(crate) whole: bool,
    pub released: Option<Instant>,
    spans: Vec<Timed>,
    steps: Vec<StepRun>,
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

    pub fn trace(&mut self, fallback: Instant) -> Vec<trace::Span> {
        let mut spans = std::mem::take(&mut self.spans);
        spans.extend(self.live.take_spans());
        trace::spans(&spans, self.released.unwrap_or(fallback))
    }

    pub fn steps(&mut self, fallback: Instant) -> Vec<StepSpan> {
        let mut steps = std::mem::take(&mut self.steps);
        steps.extend(self.live.take_steps());
        record::spans(&steps, self.released.unwrap_or(fallback))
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

    pub(crate) fn note(&mut self, asked: Option<Timed>, steps: Vec<StepRun>) {
        if let Some(asked) = asked {
            self.mark(asked);
        }
        self.steps.extend(steps);
    }

    fn keep(&mut self, raw: String, part: CleanedPart) {
        self.note(part.asked, part.steps);
        self.blocks.extend(part.composed.map(|block| (raw, block)));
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
        let services = services(to, false, words + said);
        if let Some(owned) = services.shared() {
            self.start(pending, upto, said, before, to, owned);
            return landed;
        }
        let at = Where {
            part: Part::Block { said, last: false },
            before: &before,
            target: to.target,
            category: to.category,
            record_steps: true,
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
                record_steps: true,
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

    #[cfg_attr(feature = "fakes", visibility::make(pub))]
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
        record_steps: true,
    };
    let mut cleaned = clean_part(&cleaning.raw, &at, dictation_steps(), &services);
    if let Some(composed) = cleaned.composed.as_mut() {
        composed.fallback = Some(lost);
    }
    cleaned.answered = Some(false);
    cleaned.asked = Some(Timed {
        stage: Stage::Model,
        start: Instant::now(),
        took: Duration::ZERO,
        detail: Detail {
            words: trace::words(&cleaned.spoken),
            ..Detail::default()
        },
    });
    cleaned
}

#[cfg(feature = "fakes")]
impl Draft {
    pub fn blocks(&self) -> &[(String, Composed)] {
        &self.blocks
    }
    pub fn whole(&self) -> bool {
        self.whole
    }
}
