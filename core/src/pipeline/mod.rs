//! One dictation from audio to text: trim, recognise, clean up, record.

pub mod blocks;
pub mod cleanup;
pub mod live;
pub mod speech;
pub mod transcribe;

use crate::context::{categorize, Category, Target};
use crate::format;
use crate::llm::Rewriter;
use crate::settings::Settings;
use crate::store::{Clock, Dictation, Store};
use crate::trace::{self, Detail, Stage, Timed};
use crate::{audio, Result};
use blocks::Blocks;
use cleanup::{CleanupService, Command, Context, Model, Part, Rules, Text};
use live::Live;
use serde::Serialize;
use speech::VoiceDetector;
use std::time::Instant;
use transcribe::{Hint, Recognizer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Hook {
    Speech,
    Transcribe,
    Cleanup,
}

impl Hook {
    pub const ALL: [Hook; 3] = [Hook::Speech, Hook::Transcribe, Hook::Cleanup];

    pub fn name(self) -> &'static str {
        match self {
            Hook::Speech => "speech",
            Hook::Transcribe => "transcribe",
            Hook::Cleanup => "cleanup",
        }
    }
}

pub struct Services<'a> {
    pub speech: &'a mut speech::Services,
    pub detector: Option<&'a mut dyn VoiceDetector>,
    pub recognizer: &'a mut dyn Recognizer,
    pub rewriter: Option<&'a dyn Rewriter>,
}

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

/// Where composed text is going and with what.
pub struct Destination<'a> {
    pub target: &'a Target,
    pub category: Category,
    pub settings: &'a Settings,
    pub store: &'a Store,
    pub rewriter: Option<&'a dyn Rewriter>,
}

impl Destination<'_> {
    fn context(&self, model: bool) -> Context {
        Context::gather(self.store, self.settings, self.target, self.category, model)
    }
}

fn clean_text(raw: &str, context: &Context, rewriter: Option<&dyn Rewriter>, cooling: bool) -> Text {
    let model = rewriter.map(|rewriter| Model { rewriter, cooling });
    let mut services: Vec<&dyn CleanupService> = vec![&Rules];
    services.extend(model.as_ref().map(|model| model as &dyn CleanupService));
    cleanup::run(&services, raw, context).unwrap_or_default()
}

fn settle(
    text: Text,
    context: &Context,
    store: &Store,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
) -> (Option<Composed>, Option<Timed>) {
    if let Some(ok) = text.model_ok {
        circuit.record(now_ms, ok);
    }
    let mut out = Composed {
        rewritten: text.rewritten,
        fixes: text.fixes,
        press_enter: text.press_enter,
        rewrite_ms: text.rewrite_ms,
        fallback: text.fallback.clone(),
        ..Composed::default()
    };
    if context.whole() {
        let _ = store.record_hits(&context.rules, &text.fired);
    } else {
        out.fired = context.rules.origins_of(&text.fired);
    }
    let said = text.said();
    out.text = text.text;
    (said.then_some(out), text.asked)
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

fn compose_part(
    raw: &str,
    to: &Destination,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
    part: Part,
) -> (Option<Composed>, Option<Timed>) {
    let mut context = to.context(to.rewriter.is_some() && to.settings.rewrite.enabled);
    context.part = part;
    let text = clean_text(raw, &context, to.rewriter, circuit.cooling(now_ms));
    settle(text, &context, to.store, (circuit, now_ms))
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
    done: Vec<(String, Composed)>,
    said: usize,
    rest: &[String],
    to: &Destination,
    circuit: (&mut RewriteCircuit, u64),
) -> (Option<Composed>, Option<Timed>) {
    let literal = to.category.literal();
    let before = blocks::join(
        done.iter().map(|(raw, block)| (raw.as_str(), block.text.as_str())),
        literal,
    );
    let rest = rest.join(" ");
    let (last, asked) = compose_part(
        &rest,
        to,
        circuit,
        Part::Block {
            before,
            said,
            last: true,
        },
    );
    let mut out = last.clone().unwrap_or_default();
    let all: Vec<(&str, &Composed)> = done
        .iter()
        .map(|(raw, block)| (raw.as_str(), block))
        .chain(last.as_ref().map(|block| (rest.as_str(), block)))
        .collect();
    let joined = blocks::join(all.iter().map(|(raw, block)| (*raw, block.text.as_str())), literal);
    // The dictation is done: now the dictionary and snippets it used count.
    let fired: Vec<(bool, i64)> = all.iter().flat_map(|(_, block)| block.fired.iter().copied()).collect();
    let _ = to.store.record_origin_hits(&fired);
    out.fired.clear();
    out.text = if literal { joined } else { format::apply_style(&joined, to.category.style(&to.settings.styles)) };
    out.rewritten = all.iter().any(|(_, block)| block.rewritten);
    out.fixes = all.iter().map(|(_, block)| block.fixes).sum();
    out.fallback = all.iter().rev().find_map(|(_, block)| block.fallback.clone());
    ((!out.text.is_empty() || out.press_enter).then_some(out), asked)
}

pub fn run(request: &Request, settings: &Settings, store: &Store, services: Services) -> Result<Outcome> {
    run_guarded(request, settings, store, services, (&mut RewriteCircuit::default(), 0))
}

/// Runs a dictation with the controller's persistent rewrite circuit.
pub fn run_guarded(
    request: &Request,
    settings: &Settings,
    store: &Store,
    services: Services,
    circuit: (&mut RewriteCircuit, u64),
) -> Result<Outcome> {
    Pipeline::default().finish(request, settings, store, services, circuit)
}

/// A dictation in progress: recognised piece by piece as it is spoken, and,
/// when the language model is on, cleaned up in blocks of whole sentences.
/// When the user stops, only the last block is left to clean up, so the wait
/// after a long dictation is no longer than after a short one.
#[derive(Debug, Default)]
pub struct Pipeline {
    pub live: Live,
    pub blocks: Blocks,
    taken: usize,
    heard: Vec<f32>,
    gate: Option<(Instant, std::time::Duration)>,
    pub released: Option<Instant>,
    spans: Vec<Timed>,
}

impl Pipeline {
    pub fn new(live: Live) -> Pipeline {
        Pipeline {
            live,
            ..Pipeline::default()
        }
    }

    pub fn taken(&self) -> usize {
        self.taken
    }

    pub fn trace(&mut self, fallback: Instant) -> Vec<trace::Span> {
        let mut spans = std::mem::take(&mut self.spans);
        spans.extend(self.blocks.take_spans());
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

    pub fn hear(&mut self, audio: &[f32], services: &mut Services) {
        if self.taken == 0 {
            speech::begin(services.speech, services.recognizer.streams());
        }
        if audio.is_empty() {
            return;
        }
        let started = Instant::now();
        self.heard.extend(speech::process(services.speech, audio));
        self.taken += audio.len();
        if !services.speech.is_empty() {
            let (_, took) = self.gate.get_or_insert((started, std::time::Duration::ZERO));
            *took += started.elapsed();
        }
    }

    pub fn listen(
        &mut self,
        services: &mut Services,
        to: &Destination,
        command: bool,
        circuit: (&mut RewriteCircuit, u64),
    ) {
        if !self.live.listening() {
            return;
        }
        let vocabulary = to.store.vocabulary();
        let hint = Hint {
            language: &to.settings.speech.language,
            vocabulary: &vocabulary,
            previous: "",
        };
        let pending = &self.heard[self.live.done().min(self.heard.len())..];
        let advanced = matches!(
            self.live.advance(
                pending,
                services.recognizer,
                speech::reborrow(&mut services.detector),
                &hint
            ),
            Ok(true)
        );
        if command || !(advanced || self.blocks.cleaning()) {
            return;
        }
        self.blocks.clean(self.live.pieces(), to, circuit);
    }

    pub fn finish(
        &mut self,
        request: &Request,
        settings: &Settings,
        store: &Store,
        mut services: Services,
        (circuit, now_ms): (&mut RewriteCircuit, u64),
    ) -> Result<Outcome> {
        let started = Instant::now();
        let rest = &request.audio[self.taken.min(request.audio.len())..];
        self.hear(rest, &mut services);
        let flushing = Instant::now();
        self.heard.extend(speech::finish(services.speech));
        if let Some((start, took)) = self.gate.take() {
            self.mark(Timed {
                stage: Stage::Gate,
                start,
                took: took + flushing.elapsed(),
                detail: Detail {
                    audio_ms: Some((self.taken as u64 * 1000 / audio::RATE as u64) as u32),
                    ..Detail::default()
                },
            });
        }
        let vocabulary = store.vocabulary();
        let hint = Hint {
            language: &settings.speech.language,
            vocabulary: &vocabulary,
            previous: "",
        };
        let recognizing = Instant::now();
        let finished = self.live.finish(
            &self.heard,
            services.recognizer,
            speech::reborrow(&mut services.detector),
            &hint,
        );
        self.mark(Timed::since(Stage::Speech, recognizing));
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
            speech_model: services.recognizer.name().to_string(),
            asr_ms,
            ..Dictation::default()
        };
        let to = Destination {
            target: &request.target,
            category,
            settings,
            store,
            rewriter: services.rewriter,
        };
        let mut press_enter = false;
        if request.command {
            let cleaning = Instant::now();
            let mut context = to.context(true);
            context.selection = request.selection.to_string();
            let command = Command {
                rewriter: services.rewriter,
            };
            let done = cleanup::run(&[&command], &raw, &context);
            if let Some(asked) = done.as_ref().ok().and_then(|text| text.asked).or_else(|| {
                services
                    .rewriter
                    .is_some()
                    .then(|| Timed::since(Stage::Model, cleaning))
            }) {
                self.blocks.mark(asked);
            }
            self.mark(Timed::since(Stage::Cleanup, cleaning));
            let text = done?;
            record.rewrite_ms = text.rewrite_ms;
            record.text = text.text;
            record.rewritten = true;
        } else {
            // A block still with the model was started while the user spoke.
            if self.blocks.cleaning() {
                let waited = Instant::now();
                self.blocks.settle(&to, (&mut *circuit, now_ms));
                self.mark(Timed::since(Stage::Settle, waited));
            }
            let cleaning = Instant::now();
            let done = std::mem::take(&mut self.blocks.done);
            let (used, whole) = (self.blocks.used, self.blocks.whole);
            let rest = &heard.parts[used.min(heard.parts.len())..];
            // Blocks that came to nothing still used their words. A correction
            // that may undo part of a cleaned-up block means starting over, and
            // so do blocks whose words the recogniser later heard differently.
            let composed = if used == 0 || whole || heard.revised || format::reaches_back(&rest.join(" ")) {
                compose_part(&raw, &to, (circuit, now_ms), Part::Whole)
            } else {
                let said = heard.parts[..used.min(heard.parts.len())]
                    .iter()
                    .map(|part| part.split_whitespace().count())
                    .sum();
                finish_blocks(done, said, rest, &to, (circuit, now_ms))
            };
            let (composed, asked) = composed;
            if let Some(asked) = asked {
                self.blocks.mark(asked);
            }
            self.mark(Timed::since(Stage::Cleanup, cleaning));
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
            record.rewrite_model = services.rewriter.map(|r| r.model().to_string()).unwrap_or_default();
        }
        record.words = record.text.split_whitespace().count() as u32;
        record.total_ms = started.elapsed().as_millis() as u32;
        record.trace = self.trace(started);
        let paste = if request.command { record.text.clone() } else { paste_form(&record.text, category) };
        Ok(Outcome::Text {
            paste,
            record: Box::new(record),
            press_enter,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::tone;
    use crate::llm::Scripted;
    use crate::pipeline::blocks::join as join_blocks;
    use crate::pipeline::speech::Sounding;
    use crate::pipeline::transcribe::Fixed;
    use crate::settings::{Cleanup, Style};
    use crate::trace::ModelTime;

    fn run(
        request: &Request,
        settings: &Settings,
        store: &Store,
        recognizer: &mut dyn Recognizer,
        rewriter: Option<&dyn Rewriter>,
    ) -> Result<Outcome> {
        let services = Services {
            speech: &mut [],
            detector: None,
            recognizer,
            rewriter,
        };
        super::run(request, settings, store, services)
    }

    fn run_live(
        request: &Request,
        draft: &mut Pipeline,
        settings: &Settings,
        store: &Store,
        recognizer: &mut dyn Recognizer,
        rewriter: Option<&dyn Rewriter>,
        circuit: (&mut RewriteCircuit, u64),
    ) -> Result<Outcome> {
        let services = Services {
            speech: &mut [],
            detector: Some(&mut Sounding),
            recognizer,
            rewriter,
        };
        draft.finish(request, settings, store, services, circuit)
    }

    const NOW: Clock = Clock {
        now: 1_800_000_000,
        offset_min: 330,
    };

    fn request<'a>(audio: &'a [f32], app: &str) -> Request<'a> {
        Request {
            audio,
            target: Target {
                app: app.into(),
                process: String::new(),
                title: String::new(),
            },
            command: false,
            selection: "",
            clock: NOW,
        }
    }

    // Kept on one line so that the line that can only run when a test is
    // about to fail is not counted as unexecuted code.
    #[rustfmt::skip]
    fn text(outcome: Result<Outcome>) -> (String, Dictation, bool) {
        let outcome = outcome.unwrap();
        let shown = format!("{outcome:?}");
        let Outcome::Text { paste, record, press_enter } = outcome else { panic!("not text: {shown}") };
        (paste, *record, press_enter)
    }

    /// Forty-odd words, as a recogniser might hear the first part of a long dictation.
    const FIRST: &str = "um so the plan for the launch is simple we finish the review on monday we fix whatever it finds on tuesday and wednesday and we ship on thursday morning if nothing else comes up before then and the build stays green.";

    /// A draft whose first piece, `first`, was recognised while recording.
    fn drafted(asr: &mut Fixed, audio: &[f32]) -> Pipeline {
        let mut live = Live::default();
        let hint = Hint {
            language: "en",
            vocabulary: &[],
            previous: "",
        };
        assert!(live
            .advance(&audio[..5000 * 16], asr, Some(&mut Sounding), &hint)
            .unwrap());
        Pipeline::new(live)
    }

    fn spoken() -> Vec<f32> {
        [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat()
    }

    #[test]
    fn a_long_dictation_is_cleaned_up_in_blocks_while_it_is_spoken() {
        let store = Store::memory();
        let settings = Settings {
            press_enter: true,
            ..Settings::default()
        };
        let audio = spoken();
        let mut asr = Fixed::new(&[FIRST, "and that is all for this week press enter"]);
        let mut draft = drafted(&mut asr, &audio);
        let llm = Scripted::new(vec![
            Ok("The plan for the launch is simple. We finish the review on Monday, fix what it finds on Tuesday and Wednesday, and ship on Thursday morning if the build stays green.".into()),
            Ok("And that is all for this week.".into()),
        ]);
        let target = Target {
            app: "WhatsApp".into(),
            ..Target::default()
        };
        let mut circuit = RewriteCircuit::default();
        let to = Destination {
            target: &target,
            category: Category::Personal,
            settings: &settings,
            store: &store,
            rewriter: Some(&llm),
        };
        // The first block is cleaned up before the user has stopped.
        assert!(draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        assert_eq!(llm.seen.borrow().len(), 1);
        assert!(!llm.seen.borrow()[0].1.contains("EARLIER"));
        // Nothing new: nothing more to clean up.
        assert!(!draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        let outcome = run_live(
            &request(&audio, "WhatsApp"),
            &mut draft,
            &settings,
            &store,
            &mut asr,
            Some(&llm),
            (&mut circuit, 0),
        );
        let (paste, record, enter) = text(outcome);
        // Casual style drops only the closing full stop, not the one between blocks.
        assert_eq!(
            paste,
            "The plan for the launch is simple. We finish the review on Monday, fix what it finds on Tuesday and Wednesday, and ship on Thursday morning if the build stays green. And that is all for this week "
        );
        assert!(enter && record.rewritten);
        assert_eq!(record.raw, format!("{FIRST} and that is all for this week press enter"));
        let of = |stage: Stage| -> Vec<&crate::trace::Span> {
            record.trace.iter().filter(|span| span.stage == stage).collect()
        };
        let models = of(Stage::Model);
        assert_eq!(
            models.iter().map(|span| span.detail.chunk).collect::<Vec<_>>(),
            [Some(0), Some(1)]
        );
        assert!(models[0].at_ms <= 0 && models[1].at_ms >= 0);
        assert_eq!(models[1].detail.words, Some(7));
        let pieces = of(Stage::Piece);
        assert_eq!(
            pieces.iter().map(|span| span.detail.chunk).collect::<Vec<_>>(),
            [Some(0), Some(1)]
        );
        assert_eq!(pieces[0].detail.words, crate::trace::words(FIRST));
        assert_eq!(
            (
                of(Stage::Speech).len(),
                of(Stage::Cleanup).len(),
                of(Stage::Settle).len()
            ),
            (1, 1, 0)
        );
        assert!(!of(Stage::Detect).is_empty());
        // The last block was told what came before it.
        let seen = llm.seen.borrow();
        assert!(seen[1].1.contains("EARLIER (already typed") && seen[1].1.contains("build stays green."));
        assert!(seen[1].1.contains("RAW:\n<<<\nand that is all for this week\n>>>"));
    }

    #[test]
    fn blocks_wait_for_enough_finished_sentences_and_a_working_model() {
        let store = Store::memory();
        let settings = Settings::default();
        let target = Target::default();
        let llm = Scripted::new(vec![]);
        let mut circuit = RewriteCircuit::default();
        let to = |rewriter| Destination {
            target: &target,
            category: Category::Other,
            settings: &settings,
            store: &store,
            rewriter,
        };
        let audio = spoken();
        for first in ["too short to bother with.", &FIRST.replace('.', "")] {
            let mut asr = Fixed::new(&[first]);
            let mut draft = drafted(&mut asr, &audio);
            assert!(
                !draft
                    .blocks
                    .clean(draft.live.pieces(), &to(Some(&llm)), (&mut circuit, 0)),
                "{first}"
            );
        }
        let mut asr = Fixed::new(&[FIRST]);
        let mut draft = drafted(&mut asr, &audio);
        assert!(!draft.blocks.clean(draft.live.pieces(), &to(None), (&mut circuit, 0)));
        let mut cooling = RewriteCircuit {
            failures: 2,
            retry_at_ms: 100,
        };
        assert!(!draft
            .blocks
            .clean(draft.live.pieces(), &to(Some(&llm)), (&mut cooling, 0)));
        let mut off = settings.clone();
        off.rewrite.level = Cleanup::None;
        let raw = Destination {
            settings: &off,
            ..to(Some(&llm))
        };
        assert!(!draft.blocks.clean(draft.live.pieces(), &raw, (&mut circuit, 0)));
        assert!(llm.seen.borrow().is_empty());
    }

    #[test]
    fn a_shared_model_cleans_up_a_block_on_its_own_thread() {
        let store = Store::memory();
        let settings = Settings::default();
        let audio = spoken();
        let mut asr = Fixed::new(&[FIRST, "and that is all for this week"]);
        let mut draft = drafted(&mut asr, &audio);
        let llm = crate::llm::Sharing::new(vec![
            Ok("The plan is simple.".into()),
            Ok("That is all for this week.".into()),
        ]);
        let target = Target::default();
        let to = Destination {
            target: &target,
            category: Category::Other,
            settings: &settings,
            store: &store,
            rewriter: Some(&llm),
        };
        let mut circuit = RewriteCircuit::default();
        let thinking = llm.0.lock().unwrap();
        // The block goes off to the model, and the caller carries on.
        assert!(!draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        assert!(draft.blocks.cleaning());
        assert!(!draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        drop(thinking);
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while !draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)) {
            assert!(Instant::now() < deadline, "timed out");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(!draft.blocks.cleaning());
        let (paste, record, _) = text(run_live(
            &request(&audio, "A"),
            &mut draft,
            &settings,
            &store,
            &mut asr,
            Some(&llm),
            (&mut circuit, 0),
        ));
        assert_eq!(paste, "The plan is simple. That is all for this week. ");
        assert!(record.rewritten);
        assert_eq!(llm.seen().len(), 2);
    }

    #[test]
    fn finishing_waits_for_a_block_still_with_the_model() {
        let store = Store::memory();
        let settings = Settings::default();
        let audio = spoken();
        let mut asr = Fixed::new(&[FIRST, "and that is all for this week"]);
        let mut draft = drafted(&mut asr, &audio);
        let llm = crate::llm::Sharing::new(vec![
            Ok("The plan is simple.".into()),
            Ok("That is all for this week.".into()),
        ]);
        let target = Target::default();
        let to = Destination {
            target: &target,
            category: Category::Other,
            settings: &settings,
            store: &store,
            rewriter: Some(&llm),
        };
        let mut circuit = RewriteCircuit::default();
        assert!(!draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        assert!(draft.blocks.cleaning());
        let (paste, record, _) = text(run_live(
            &request(&audio, "A"),
            &mut draft,
            &settings,
            &store,
            &mut asr,
            Some(&llm),
            (&mut circuit, 0),
        ));
        assert_eq!(paste, "The plan is simple. That is all for this week. ");
        assert_eq!(
            record.trace.iter().filter(|span| span.stage == Stage::Settle).count(),
            1
        );
    }

    #[test]
    fn a_dictionary_change_while_the_model_thinks_counts_the_right_entry() {
        let store = Store::memory();
        store.add_word("review", "code review", "manual", NOW).unwrap();
        let settings = Settings::default();
        let audio = spoken();
        let mut asr = Fixed::new(&[FIRST]);
        let mut draft = drafted(&mut asr, &audio);
        let llm = crate::llm::Sharing::new(vec![Err("down".into())]);
        let target = Target::default();
        let to = Destination {
            target: &target,
            category: Category::Other,
            settings: &settings,
            store: &store,
            rewriter: Some(&llm),
        };
        let mut circuit = RewriteCircuit::default();
        let thinking = llm.0.lock().unwrap();
        assert!(!draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        // An entry that sorts first moves the others along.
        store.add_word("zzz", "aardvark", "manual", NOW).unwrap();
        drop(thinking);
        draft.blocks.settle(&to, (&mut circuit, 0));
        let fired: Vec<(bool, i64)> = draft
            .blocks
            .done
            .iter()
            .flat_map(|(_, block)| block.fired.clone())
            .collect();
        store.record_origin_hits(&fired).unwrap();
        let words = store.dictionary().unwrap();
        let hits = |term: &str| words.iter().find(|word| word.term == term).unwrap().hits;
        assert_eq!((hits("code review"), hits("aardvark")), (1, 0));
    }

    #[test]
    fn press_enter_and_corrections_keep_their_meaning_across_blocks() {
        let store = Store::memory();
        let settings = Settings {
            press_enter: true,
            ..Settings::default()
        };
        let target = Target::default();
        let audio = spoken();
        let llm = Scripted::new(vec![Ok("All of it, cleaned at the end.".into())]);
        let to = Destination {
            target: &target,
            category: Category::Other,
            settings: &settings,
            store: &store,
            rewriter: Some(&llm),
        };
        let mut circuit = RewriteCircuit::default();
        // A block that ends in "press enter" may be the end: it waits.
        let ending = format!("{} press enter.", FIRST.trim_end_matches('.'));
        let mut asr = Fixed::new(&[&ending]);
        let mut draft = drafted(&mut asr, &audio);
        assert!(!draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        let (paste, _, enter) = text(run_live(
            &request(&audio[..5000 * 16], "A"),
            &mut draft,
            &settings,
            &store,
            &mut asr,
            Some(&llm),
            (&mut circuit, 0),
        ));
        assert!(enter && !paste.to_lowercase().contains("press enter"), "{paste}");

        // "Scratch that" after a cleaned-up block: the whole is cleaned up again.
        let llm = Scripted::new(vec![
            Ok("The plan is to ship on Thursday.".into()),
            Ok("The plan is to ship on Friday.".into()),
        ]);
        let to = Destination {
            rewriter: Some(&llm),
            ..to
        };
        let mut asr = Fixed::new(&[FIRST, "scratch that we ship on friday"]);
        let mut draft = drafted(&mut asr, &audio);
        assert!(draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        let (paste, _, _) = text(run_live(
            &request(&audio, "A"),
            &mut draft,
            &settings,
            &store,
            &mut asr,
            Some(&llm),
            (&mut circuit, 0),
        ));
        assert_eq!(paste, "The plan is to ship on Friday. ");
        assert!(llm.seen.borrow()[1].1.contains(FIRST) && !llm.seen.borrow()[1].1.contains("EARLIER"));

        // A correction in a later piece stops cleaning up in blocks altogether.
        let llm = Scripted::new(vec![
            Ok("First.".into()),
            Ok("The plan for the launch is simple.".into()),
        ]);
        let to = Destination {
            rewriter: Some(&llm),
            ..to
        };
        let correction = format!("no wait {}", FIRST.replace("monday", "tuesday"));
        let longer = [spoken(), vec![0.0; 16_000]].concat();
        let mut asr = Fixed::new(&[FIRST, &correction]);
        let mut draft = drafted(&mut asr, &longer);
        assert!(draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        let hint = Hint::default();
        let now = &longer[draft.live.done()..];
        assert!(draft.live.advance(now, &mut asr, Some(&mut Sounding), &hint).unwrap());
        assert!(!draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        assert!(draft.blocks.whole);
        let (paste, _, _) = text(run_live(
            &request(&longer, "A"),
            &mut draft,
            &settings,
            &store,
            &mut asr,
            Some(&llm),
            (&mut circuit, 0),
        ));
        assert_eq!(paste, "The plan for the launch is simple. ");
    }

    #[test]
    fn blocks_a_streaming_model_heard_differently_in_the_end_are_cleaned_up_again() {
        let store = Store::memory();
        let settings = Settings::default();
        let target = Target::default();
        let llm = Scripted::new(vec![
            Ok("The plan for the launch is simple.".into()),
            Ok("The plan for the lunch is simple, and that is all.".into()),
        ]);
        let to = Destination {
            target: &target,
            category: Category::Other,
            settings: &settings,
            store: &store,
            rewriter: Some(&llm),
        };
        let mut circuit = RewriteCircuit::default();
        let audio = tone(3000, 0.3);
        let mut asr = crate::pipeline::transcribe::Talker::new(
            &[&format!("{FIRST} And")],
            &format!("{} And that is all.", FIRST.replace("launch", "lunch")),
        );
        let mut live = Live::default();
        assert!(live
            .advance(
                &audio,
                &mut asr,
                Some(&mut Sounding),
                &Hint {
                    language: "en",
                    ..Hint::default()
                }
            )
            .unwrap());
        let mut draft = Pipeline::new(live);
        assert!(draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        let (paste, record, _) = text(run_live(
            &request(&audio, "A"),
            &mut draft,
            &settings,
            &store,
            &mut asr,
            Some(&llm),
            (&mut circuit, 0),
        ));
        assert_eq!(paste, "The plan for the lunch is simple, and that is all. ");
        assert!(record.raw.contains("lunch"));
        let seen = llm.seen.borrow();
        assert!(seen[1].1.contains("lunch") && !seen[1].1.contains("EARLIER"));
    }

    #[test]
    fn blocks_count_the_whole_dictation_for_the_model_and_the_dictionary() {
        let store = Store::memory();
        store.add_word("launch", "Launch", "manual", NOW).unwrap();
        let mut settings = Settings::default();
        // Under the threshold, nothing is cleaned up early.
        settings.rewrite.min_words = 50;
        let audio = spoken();
        let mut asr = Fixed::new(&[FIRST]);
        let llm = Scripted::new(vec![]);
        let mut draft = drafted(&mut asr, &audio);
        let early = Destination {
            target: &Target::default(),
            category: Category::Other,
            settings: &settings,
            store: &store,
            rewriter: Some(&llm),
        };
        assert!(!draft
            .blocks
            .clean(draft.live.pieces(), &early, (&mut RewriteCircuit::default(), 0)));
        // The last block is under the threshold, the dictation is not.
        settings.rewrite.min_words = 40;
        let target = Target::default();
        let llm = Scripted::new(vec![
            Ok("The plan for the launch is simple.".into()),
            Ok("And the launch is on.".into()),
        ]);
        let to = Destination {
            target: &target,
            category: Category::Other,
            settings: &settings,
            store: &store,
            rewriter: Some(&llm),
        };
        let mut circuit = RewriteCircuit::default();
        let audio = spoken();
        let mut asr = Fixed::new(&[FIRST, "and the launch is on for this week"]);
        let mut draft = drafted(&mut asr, &audio);
        assert!(draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        // The block was cleaned up by the model, but its dictionary use is not counted yet.
        assert_eq!(llm.seen.borrow().len(), 1);
        assert_eq!(store.dictionary().unwrap()[0].hits, 0);
        let (paste, record, _) = text(run_live(
            &request(&audio, "A"),
            &mut draft,
            &settings,
            &store,
            &mut asr,
            Some(&llm),
            (&mut circuit, 0),
        ));
        // Eight words at the end still reach the model: the dictation is long.
        assert_eq!(llm.seen.borrow().len(), 2);
        assert!(
            record.rewritten && paste.starts_with("The plan for the Launch is simple. "),
            "{paste}"
        );
        // Counted once each, when the dictation was done.
        assert_eq!(store.dictionary().unwrap()[0].hits, 2);
    }

    #[test]
    fn blocks_join_lists_on_their_own_lines_and_skip_what_came_to_nothing() {
        assert_eq!(
            join_blocks(
                [
                    ("", "We need:\n1. A budget"),
                    ("", "2. A colour scheme"),
                    ("um", ""),
                    ("", "Thanks.")
                ]
                .into_iter(),
                false
            ),
            "We need:\n1. A budget\n2. A colour scheme\nThanks."
        );
        assert_eq!(
            join_blocks([("", "One."), ("", "Two.")].into_iter(), false),
            "One. Two."
        );
        // A spoken break at the start of a block survives the join.
        assert_eq!(
            join_blocks(
                [
                    ("one", "One."),
                    ("New paragraph, two", "Two."),
                    ("new line three", "Three."),
                    ("new paragraph on the economy", "New paragraph on the economy.")
                ]
                .into_iter(),
                false
            ),
            "One.\n\nTwo.\nThree. New paragraph on the economy."
        );
        // Code and terminals take the words literally.
        assert_eq!(
            join_blocks([("ls", "ls"), ("new line", "new line")].into_iter(), true),
            "ls new line"
        );
        let store = Store::memory();
        let settings = Settings::default();
        let target = Target::default();
        let audio = spoken();
        // A block of filler, then a terminal: no style, nothing from the filler.
        let filler = format!("{}um.", "um uh ".repeat(20));
        let mut asr = Fixed::new(&[&filler, "git status"]);
        let mut draft = drafted(&mut asr, &audio);
        let llm = Scripted::new(vec![Ok("EMPTY".into()), Ok("git status".into())]);
        let mut circuit = RewriteCircuit::default();
        let to = Destination {
            target: &target,
            category: Category::Terminal,
            settings: &settings,
            store: &store,
            rewriter: Some(&llm),
        };
        assert!(draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        let (paste, record, _) = text(run_live(
            &request(&audio, "Windows Terminal"),
            &mut draft,
            &settings,
            &store,
            &mut asr,
            Some(&llm),
            (&mut circuit, 0),
        ));
        assert_eq!(paste, "git status");
        assert!(record.rewritten);
        assert_eq!(llm.seen.borrow().len(), 2);
        // Everything came to nothing: nothing is typed.
        let mut asr = Fixed::new(&[&filler, "um"]);
        let mut draft = drafted(&mut asr, &audio);
        let llm = Scripted::new(vec![Ok("EMPTY".into()), Ok("EMPTY".into())]);
        let to = Destination {
            rewriter: Some(&llm),
            category: Category::Other,
            ..to
        };
        assert!(draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        let outcome = run_live(
            &request(&audio, "A"),
            &mut draft,
            &settings,
            &store,
            &mut asr,
            Some(&llm),
            (&mut circuit, 0),
        );
        assert_eq!(outcome.unwrap(), Outcome::Nothing);
    }

    #[test]
    fn rules_only_dictation_into_a_chat_app() {
        let store = Store::memory();
        store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
        let mut settings = Settings::default();
        settings.rewrite.enabled = false;
        let mut asr = Fixed::new(&["um tell sumit the color is fine"]);
        let audio = tone(2000, 0.3);
        let (paste, record, enter) = text(run(&request(&audio, "WhatsApp"), &settings, &store, &mut asr, None));
        assert_eq!(paste, "Tell Sumedh the colour is fine ");
        assert_eq!(record.text, "Tell Sumedh the colour is fine");
        assert_eq!(
            (record.category, record.words, record.rewritten, record.fixes),
            (Category::Personal, 6, false, 3)
        );
        assert_eq!(
            (record.duration_ms, record.speech_ms, record.created_at),
            (2000, 2000, NOW.now)
        );
        assert_eq!(record.speech_model, "fixed");
        assert!(!enter);
        assert_eq!(asr.heard[0].1, "en");
        assert_eq!(asr.heard[0].2, vec!["Sumedh"]);
        assert_eq!(store.dictionary().unwrap()[0].hits, 1);
    }

    #[test]
    fn silence_noise_and_phantoms_produce_nothing() {
        let store = Store::memory();
        let settings = Settings::default();
        let mut asr = Fixed::new(&["[BLANK_AUDIO]", "Thank you.", "um uh"]);
        assert_eq!(
            run(&request(&[0.0; 16_000], "A"), &settings, &store, &mut asr, None).unwrap(),
            Outcome::Silent
        );
        assert!(asr.heard.is_empty());
        let short = tone(300, 0.3);
        assert_eq!(
            run(&request(&short, "A"), &settings, &store, &mut asr, None).unwrap(),
            Outcome::Nothing
        );
        assert_eq!(
            run(&request(&short, "A"), &settings, &store, &mut asr, None).unwrap(),
            Outcome::Nothing
        );
        assert_eq!(
            run(&request(&tone(2000, 0.3), "A"), &settings, &store, &mut asr, None).unwrap(),
            Outcome::Nothing
        );
        let mut failing = Fixed {
            answers: vec![Err("engine down".into())],
            ..Fixed::new(&[])
        };
        assert_eq!(
            run(&request(&short, "A"), &settings, &store, &mut failing, None).unwrap_err(),
            "engine down"
        );
    }

    #[test]
    fn the_language_model_rewrites_and_rules_finish() {
        let store = Store::memory();
        store
            .add_example(Category::Work, "uh ping me", "Ping me.", NOW)
            .unwrap();
        let settings = Settings::default();
        let mut asr = Fixed::new(&["so um the organization needs two things one a budget two a color scheme"]);
        let llm = Scripted::new(vec![Ok(
            "The organization needs two things:\n1. A budget\n2. A color scheme".into(),
        )]);
        let audio = tone(3000, 0.3);
        let (paste, record, _) = text(run(&request(&audio, "Slack"), &settings, &store, &mut asr, Some(&llm)));
        assert_eq!(
            paste,
            "The organisation needs two things:\n1. A budget\n2. A colour scheme"
        );
        assert!(record.rewritten);
        assert_eq!(record.rewrite_model, "scripted");
        assert!(record.fixes >= 3);
        let seen = llm.seen.borrow();
        assert!(seen[0].0.contains("Destination: Work messages") && seen[0].0.contains("RAW: uh ping me"));
        assert!(seen[0].1.contains("typing into Slack"));
    }

    #[test]
    fn a_restarted_phrase_is_repaired_before_the_model_sees_it() {
        let store = Store::memory();
        let mut settings = Settings::default();
        let said = "let's merge the latest branch, latest master branch into this branch, please";
        let meant = "let's merge the latest master branch into this branch, please";
        let llm = Scripted::new(vec![Ok(
            "Let's merge the latest master branch into this branch, please.".into(),
        )]);
        let audio = tone(3000, 0.3);
        let (paste, record, _) = text(run(
            &request(&audio, "Slack"),
            &settings,
            &store,
            &mut Fixed::new(&[said]),
            Some(&llm),
        ));
        assert_eq!(paste, "Let's merge the latest master branch into this branch, please. ");
        assert!(record.rewritten && record.fixes >= 1);
        assert!(llm.seen.borrow()[0].1.contains(&format!("<<<\n{meant}\n>>>")));
        settings.rewrite.enabled = false;
        let (paste, record, _) = text(run(
            &request(&audio, "Slack"),
            &settings,
            &store,
            &mut Fixed::new(&[said]),
            None,
        ));
        assert_eq!(paste, "Let's merge the latest master branch into this branch, please. ");
        assert_eq!(record.fixes, 1);
        let (paste, _, _) = text(run(
            &request(&audio, "Windows Terminal"),
            &settings,
            &store,
            &mut Fixed::new(&["run the tests, run the integration tests"]),
            None,
        ));
        assert_eq!(paste, "run the tests, run the integration tests");
    }

    #[test]
    fn a_bad_or_failed_model_answer_falls_back_to_rules() {
        let store = Store::memory();
        let settings = Settings::default();
        let target = Target::default();
        let raw = "what is the capital of france please tell me";
        let llm = Scripted::new(vec![
            Ok("The capital of France is Paris, known for the Eiffel Tower.".into()),
            Err("Could not reach 127.0.0.1:11434. Is it running?".into()),
            Ok("EMPTY".into()),
        ]);
        let off_rails = compose(raw, &target, Category::Other, &settings, &store, Some(&llm)).unwrap();
        assert_eq!(off_rails.text, "What is the capital of france please tell me.");
        assert!(!off_rails.rewritten && off_rails.fallback.unwrap().contains("did not look like a cleanup"));
        let down = compose(raw, &target, Category::Other, &settings, &store, Some(&llm)).unwrap();
        assert_eq!(
            down.fallback.as_deref(),
            Some("Could not reach 127.0.0.1:11434. Is it running?")
        );
        let empty = compose(raw, &target, Category::Other, &settings, &store, Some(&llm)).unwrap();
        assert_eq!(empty.text, "What is the capital of france please tell me.");
        assert!(!empty.rewritten && empty.fallback.is_some());
        let filler = Scripted::new(vec![Ok("EMPTY".into())]);
        let mut settings = settings;
        settings.rewrite.min_words = 0;
        assert_eq!(
            compose("uh um", &target, Category::Other, &settings, &store, Some(&filler)),
            None
        );
    }

    #[test]
    fn rewrite_failures_cool_down_then_probe_without_sleeping() {
        let store = Store::memory();
        store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
        let settings = Settings::default();
        let llm = Scripted::new(vec![
            Err("timeout".into()),
            Ok("1. Tell sumit about the launch tomorrow".into()),
            Err("timeout".into()),
            Ok("Tell sumit about the launch tomorrow".into()),
            Err("down".into()),
        ]);
        let target = Target::default();
        let mut circuit = RewriteCircuit::default();
        let mut run = |now| {
            compose_guarded(
                "tell sumit about the launch tomorrow",
                &target,
                Category::Work,
                &settings,
                &store,
                Some(&llm),
                (&mut circuit, now),
            )
            .unwrap()
        };
        assert!(run(0).fallback.unwrap().contains("timeout"));
        assert!(run(100).fallback.unwrap().contains("did not look"));
        let skipped = run(60_099);
        assert_eq!(skipped.text, "Tell Sumedh about the launch tomorrow.");
        assert_eq!(skipped.rewrite_ms, 0);
        assert!(skipped.fallback.unwrap().contains("temporarily skipped"));
        assert!(run(60_100).fallback.unwrap().contains("timeout"));
        assert!(run(120_100).rewritten);
        assert!(run(120_101).fallback.unwrap().contains("down"));
        assert!(!circuit.cooling(120_102));
        assert_eq!(circuit.failures(), 1);
        assert_eq!(llm.seen.borrow().len(), 5);
        assert_eq!(store.dictionary().unwrap()[0].hits, 6);
    }

    #[test]
    fn a_cooling_breaker_still_returns_nothing_for_fillers() {
        let store = Store::memory();
        let mut settings = Settings::default();
        settings.rewrite.min_words = 0;
        let llm = Scripted::new(vec![]);
        let mut circuit = RewriteCircuit {
            failures: 2,
            retry_at_ms: 100,
        };
        assert_eq!(
            compose_guarded(
                "um uh",
                &Target::default(),
                Category::Work,
                &settings,
                &store,
                Some(&llm),
                (&mut circuit, 0)
            ),
            None
        );
    }

    #[test]
    fn short_dictations_and_disabled_models_skip_the_rewrite() {
        let store = Store::memory();
        let mut settings = Settings::default();
        let llm = Scripted::new(vec![]);
        let target = Target::default();
        let short = compose(
            "sounds good to me",
            &target,
            Category::Personal,
            &settings,
            &store,
            Some(&llm),
        )
        .unwrap();
        assert_eq!(
            (short.text.as_str(), short.rewritten, short.fallback),
            ("Sounds good to me", false, None)
        );
        settings.rewrite.enabled = false;
        compose(
            "this one is long enough to be rewritten normally",
            &target,
            Category::Other,
            &settings,
            &store,
            Some(&llm),
        )
        .unwrap();
        assert!(llm.seen.borrow().is_empty());
        assert_eq!(compose("  ", &target, Category::Other, &settings, &store, None), None);
        assert_eq!(compose("um", &target, Category::Other, &settings, &store, None), None);
    }

    #[test]
    fn raw_mode_applies_only_the_users_own_words() {
        let store = Store::memory();
        store.save_snippet(None, "my email", "me@example.com").unwrap();
        let mut settings = Settings::default();
        settings.rewrite.level = Cleanup::None;
        let composed = compose(
            "um send it to my email",
            &Target::default(),
            Category::Other,
            &settings,
            &store,
            None,
        )
        .unwrap();
        assert_eq!(composed.text, "um send it to me@example.com");
        assert_eq!(composed.fixes, 1);
        assert_eq!(store.snippets().unwrap()[0].hits, 1);
    }

    #[test]
    fn press_enter_is_opt_in_and_only_at_the_end() {
        let store = Store::memory();
        let mut settings = Settings::default();
        settings.rewrite.enabled = false;
        settings.styles.other = Style::Formal;
        let target = Target::default();
        let off = compose(
            "search for flights, press enter.",
            &target,
            Category::Other,
            &settings,
            &store,
            None,
        )
        .unwrap();
        assert_eq!(
            (off.text.as_str(), off.press_enter),
            ("Search for flights, press enter.", false)
        );
        settings.press_enter = true;
        let on = compose(
            "search for flights, press enter.",
            &target,
            Category::Other,
            &settings,
            &store,
            None,
        )
        .unwrap();
        assert_eq!((on.text.as_str(), on.press_enter), ("Search for flights.", true));
        let alone = compose("Press Enter", &target, Category::Other, &settings, &store, None).unwrap();
        assert_eq!((alone.text.as_str(), alone.press_enter), ("", true));
        let middle = compose(
            "press enter to continue",
            &target,
            Category::Other,
            &settings,
            &store,
            None,
        )
        .unwrap();
        assert!(!middle.press_enter);
        let mut asr = Fixed::new(&["press enter"]);
        let audio = tone(1500, 0.3);
        let (paste, _, enter) = text(run(&request(&audio, "A"), &settings, &store, &mut asr, None));
        assert_eq!((paste.as_str(), enter), ("", true));
    }

    #[test]
    fn terminals_get_no_trailing_space_or_restyling() {
        let store = Store::memory();
        let mut settings = Settings::default();
        settings.rewrite.enabled = false;
        let mut asr = Fixed::new(&["git status"]);
        let audio = tone(1000, 0.3);
        let (paste, record, _) = text(run(
            &request(&audio, "Windows Terminal"),
            &settings,
            &store,
            &mut asr,
            None,
        ));
        assert_eq!(paste, "git status");
        assert_eq!(record.category, Category::Terminal);
    }

    #[test]
    fn command_mode_rewrites_the_selection() {
        let store = Store::memory();
        let settings = Settings::default();
        let audio = tone(1500, 0.3);
        let mut req = request(&audio, "Notes");
        req.command = true;
        req.selection = "helo wrld";
        let mut asr = Fixed::new(&["fix the typos", "fix the typos", "fix the typos"]);
        let llm = Scripted::new(vec![Ok("\"Hello world\"".into()), Ok(" ".into())]);
        let (paste, record, _) = text(run(&req, &settings, &store, &mut asr, Some(&llm)));
        assert_eq!(paste, "Hello world");
        assert!(record.command && record.rewritten);
        assert_eq!(record.raw, "fix the typos");
        let stages: Vec<Stage> = record.trace.iter().map(|span| span.stage).collect();
        for stage in [Stage::Speech, Stage::Model, Stage::Cleanup, Stage::Piece] {
            assert!(stages.contains(&stage), "{stage:?} in {stages:?}");
        }
        let model = record.trace.iter().find(|span| span.stage == Stage::Model).unwrap();
        assert_eq!(
            (model.detail.words, model.detail.model),
            (Some(3), Some(ModelTime::default()))
        );
        assert!(llm.seen.borrow()[0].1.contains("helo wrld"));
        assert_eq!(
            run(&req, &settings, &store, &mut asr, Some(&llm)).unwrap_err(),
            "The language model returned nothing for that command"
        );
        assert!(run(&req, &settings, &store, &mut asr, None)
            .unwrap_err()
            .starts_with("Command Mode needs the language model"));
    }

    #[test]
    fn hooks_have_names_and_every_stage_belongs_to_one() {
        assert_eq!(Hook::ALL.map(Hook::name), ["speech", "transcribe", "cleanup"]);
        assert_eq!(serde_json::to_value(Hook::Transcribe).unwrap(), "transcribe");
        assert_eq!(Stage::Gate.hook(), Some(Hook::Speech));
        assert_eq!(Stage::Piece.hook(), Some(Hook::Transcribe));
        assert_eq!(Stage::Model.hook(), Some(Hook::Cleanup));
        assert_eq!(Stage::Paste.hook(), None);
        let llm = Scripted::new(vec![]);
        let model = Model {
            rewriter: &llm,
            cooling: false,
        };
        let command = Command { rewriter: None };
        assert_eq!(
            [Rules.name(), model.name(), command.name()],
            ["rules", "model", "command"]
        );
    }

    #[test]
    fn a_recording_goes_through_the_speech_hook_while_it_is_made() {
        use crate::pipeline::speech::{SpeechService, VoiceGate};
        let ms = |ms: usize| ms * 16;
        let recording = [
            vec![0.0; ms(3000)],
            tone(4000, 0.3),
            vec![0.0; ms(1000)],
            tone(2000, 0.3),
            vec![0.0; ms(2000)],
        ]
        .concat();
        let store = Store::memory();
        let settings = Settings::default();
        let target = Target {
            app: "Slack".into(),
            ..Target::default()
        };
        let to = Destination {
            target: &target,
            category: Category::Work,
            settings: &settings,
            store: &store,
            rewriter: None,
        };
        let mut speech: Vec<Box<dyn SpeechService + Send>> = vec![Box::new(VoiceGate::new(Box::new(Sounding)))];
        let mut asr = Fixed::new(&["first part.", "and the rest."]);
        let mut circuit = RewriteCircuit::default();
        let mut pipeline = Pipeline::default();
        for end in (ms(100)..=recording.len()).step_by(ms(100)) {
            let mut services = Services {
                speech: &mut speech,
                detector: Some(&mut Sounding),
                recognizer: &mut asr,
                rewriter: None,
            };
            pipeline.hear(&recording[pipeline.taken()..end], &mut services);
            pipeline.listen(&mut services, &to, false, (&mut circuit, 0));
        }
        assert_eq!(asr.heard.len(), 1);
        assert!(asr.heard[0].0 < ms(5000), "{} samples", asr.heard[0].0);
        let services = Services {
            speech: &mut speech,
            detector: Some(&mut Sounding),
            recognizer: &mut asr,
            rewriter: None,
        };
        let finished = pipeline.finish(
            &request(&recording, "Slack"),
            &settings,
            &store,
            services,
            (&mut circuit, 0),
        );
        let (paste, record, _) = text(finished);
        assert_eq!(paste, "First part. And the rest. ");
        assert_eq!(record.duration_ms, 12_000);
        let gate = record.trace.iter().find(|span| span.stage == Stage::Gate).unwrap();
        assert_eq!(gate.detail.audio_ms, Some(12_000));
    }

    #[test]
    fn listening_stops_without_a_detector_and_for_commands() {
        let store = Store::memory();
        let settings = Settings::default();
        let target = Target::default();
        let to = Destination {
            target: &target,
            category: Category::Work,
            settings: &settings,
            store: &store,
            rewriter: None,
        };
        let recording = [tone(4000, 0.3), vec![0.0; 16_000]].concat();
        let mut asr = Fixed::new(&["all of it"]);
        let mut circuit = RewriteCircuit::default();
        let mut pipeline = Pipeline::default();
        for _ in 0..2 {
            let mut services = Services {
                speech: &mut [],
                detector: None,
                recognizer: &mut asr,
                rewriter: None,
            };
            pipeline.hear(&recording[pipeline.taken()..], &mut services);
            pipeline.listen(&mut services, &to, false, (&mut circuit, 0));
        }
        assert!(!pipeline.live.listening() && asr.heard.is_empty());
        let mut asr = Fixed::new(&[FIRST]);
        let mut pipeline = Pipeline::default();
        let audio = spoken();
        let mut services = Services {
            speech: &mut [],
            detector: Some(&mut Sounding),
            recognizer: &mut asr,
            rewriter: None,
        };
        pipeline.hear(&audio[..5000 * 16], &mut services);
        pipeline.listen(&mut services, &to, true, (&mut circuit, 0));
        assert_eq!(pipeline.live.pieces().len(), 1);
        assert!(!pipeline.blocks.cleaning() && pipeline.blocks.done.is_empty());
    }

    struct Vanishing;

    impl Rewriter for Vanishing {
        fn rewrite(&self, _: &str, _: &str) -> Result<String> {
            panic!("the model went away")
        }
        fn model(&self) -> &str {
            "vanishing"
        }
        fn share(&self) -> Option<Box<dyn Rewriter + Send>> {
            Some(Box::new(Vanishing))
        }
    }

    #[test]
    fn a_block_whose_model_went_away_is_left_to_the_rules() {
        let store = Store::memory();
        let settings = Settings::default();
        let audio = spoken();
        let mut asr = Fixed::new(&[FIRST]);
        let mut draft = drafted(&mut asr, &audio);
        let target = Target::default();
        let to = Destination {
            target: &target,
            category: Category::Work,
            settings: &settings,
            store: &store,
            rewriter: Some(&Vanishing),
        };
        let mut circuit = RewriteCircuit::default();
        assert!(!draft.blocks.clean(draft.live.pieces(), &to, (&mut circuit, 0)));
        draft.blocks.settle(&to, (&mut circuit, 0));
        let (raw, block) = &draft.blocks.done[0];
        assert_eq!(raw, FIRST);
        assert_eq!(block.fallback.as_deref(), Some("The work stopped unexpectedly"));
        assert!(!block.rewritten && block.text.starts_with("So the plan"));
        assert_eq!((circuit.failures(), Vanishing.model()), (1, "vanishing"));
    }

    #[test]
    fn literal_blocks_never_break_a_line() {
        assert_eq!(
            join_blocks(
                [("echo ready", "echo ready"), ("1. echo next", "1. echo next")].into_iter(),
                true
            ),
            "echo ready 1. echo next"
        );
    }

    #[test]
    fn the_model_minimum_counts_the_words_said_before_restarts_are_repaired() {
        let store = Store::memory();
        let mut settings = Settings::default();
        settings.rewrite.min_words = 7;
        let llm = Scripted::new(vec![Ok("Run the unit tests.".into())]);
        let composed = compose(
            "run the tests, run the unit tests",
            &Target::default(),
            Category::Work,
            &settings,
            &store,
            Some(&llm),
        )
        .unwrap();
        assert!(composed.rewritten);
    }

    #[test]
    fn nothing_typed_counts_no_dictionary_hits() {
        let store = Store::memory();
        store.add_word("um", "erm", "manual", NOW).unwrap();
        let mut settings = Settings::default();
        settings.rewrite.min_words = 1;
        let llm = Scripted::new(vec![Ok("EMPTY".into())]);
        let composed = compose("um", &Target::default(), Category::Code, &settings, &store, Some(&llm));
        assert!(composed.is_none());
        assert_eq!(store.dictionary().unwrap()[0].hits, 0);
    }
}
