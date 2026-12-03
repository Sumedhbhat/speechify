//! The nightly teacher: a larger speech model and a larger language model
//! review the day's dictations, and what they find teaches the everyday
//! (student) models.
//!
//! Nothing is fine-tuned on the user's machine. The student improves in
//! three ways: recurring recognition mistakes become dictionary corrections,
//! ideal results become worked examples in the cleanup prompt, and every
//! reviewed dictation can be exported as training data.

use crate::asr::{strip_tags, Hint, Recognizer};
use crate::context::Target;
use crate::diff::{normalize, wer, words};
use crate::format::Replacement;
use crate::learn::{corrections, corroborated, evidence, notable_terms, Evidence};
use crate::llm::{vet_cleanup, Rewriter};
use crate::pipeline::compose;
use crate::settings::Settings;
use crate::store::{Clock, Dictation, Store, MAX_TERM};
use crate::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Report {
    pub reviewed: u32,
    /// Recordings that could not be read.
    pub skipped: u32,
    /// The everyday model's word error rate against the teacher.
    pub average_wer: Option<f64>,
    /// Corrections added to the dictionary in this run.
    pub learned: Vec<Replacement>,
    /// Corrections seen but not yet often enough to add.
    pub pending: u32,
    /// Worked examples added to the cleanup prompt.
    pub examples: u32,
}

fn same_words(a: &str, b: &str) -> bool {
    let fold = |text: &str| words(text).into_iter().map(normalize).collect::<Vec<_>>();
    fold(a) == fold(b)
}

/// Counts corrections and adds each to the dictionary once it has been seen
/// `learn_after` times.
struct Learner<'a> {
    store: &'a Store,
    settings: &'a Settings,
    clock: Clock,
    student: &'a str,
    /// The text the corrections were made to.
    written: &'a str,
    /// The recogniser's confidence in each word of `student`.
    heard: &'a [crate::asr::Heard],
}

impl Learner<'_> {
    /// Counts corrections by the evidence for each (see `learn::evidence`).
    /// Changes of meaning or fact are dropped. Names and terms are learned at
    /// once if the recogniser was unsure of them, otherwise once they have come
    /// up `learn_after` times. Everything else only waits as a suggestion.
    fn take(&self, found: Vec<Replacement>, source: &str, report: &mut Report) -> Result<()> {
        for correction in found {
            if correction.from.chars().count() > MAX_TERM || correction.to.chars().count() > MAX_TERM {
                continue;
            }
            // Zero means it is already in the dictionary, or the user deleted it.
            let enough = self.settings.teacher.learn_after;
            let (weight, automatic) = match evidence(&correction, self.written, self.heard) {
                Evidence::None => continue,
                Evidence::Strong => (enough, true),
                Evidence::Repeat
                    if source == "teacher" && corroborated(&correction, self.student, &self.store.vocabulary()) =>
                {
                    (enough, true)
                }
                Evidence::Repeat => (1, true),
                Evidence::Ask => (1, false),
            };
            let count = self.store.suggest(&correction.from, &correction.to, weight)?;
            if automatic && count >= enough && self.settings.auto_learn {
                self.store
                    .accept(&correction.from, &correction.to, source, self.clock)?;
                report.learned.push(correction);
            } else if count > 0 {
                report.pending += 1;
            }
        }
        Ok(())
    }
}

/// Records the user's corrected text for a dictation and learns from it at
/// once: a correction made by hand needs no second opinion.
pub fn learn_from_edit(
    store: &Store,
    settings: &Settings,
    id: i64,
    text: &str,
    clock: Clock,
) -> Result<Vec<Replacement>> {
    let before = store.dictation(id)?;
    store.set_edited(id, text)?;
    let mut report = Report::default();
    if settings.auto_learn && !before.command {
        let learner = Learner {
            store,
            settings,
            clock,
            student: &before.raw,
            written: &before.text,
            heard: &before.heard,
        };
        learner.take(corrections(&before.text, text), "edit", &mut report)?;
    }
    if !same_words(&before.text, text) && !text.trim().is_empty() && !before.command {
        store.add_example(before.category, &before.raw, text.trim(), clock)?;
    } else if before.edited.is_some()
        && !before.command
        && store.remove_example(&before.raw, before.edited.as_deref())?
    {
        // Another dictation of the same words may still have a valid user edit.
        if let Some(other) = store.all()?.into_iter().rev().find(|d| {
            d.id != id
                && !d.command
                && d.raw == before.raw
                && d.edited.as_ref().is_some_and(|gold| !same_words(gold, &d.text))
        }) {
            store.add_example(other.category, &other.raw, other.edited.as_ref().unwrap(), clock)?;
        }
    }
    Ok(report.learned)
}

/// Reviews unreviewed dictations. `load_audio` reads a stored recording;
/// `keep_going` is polled between dictations so the run can stop when the
/// user starts dictating.
pub fn review(
    store: &Store,
    settings: &Settings,
    recognizer: &mut dyn Recognizer,
    rewriter: Option<&dyn Rewriter>,
    load_audio: &dyn Fn(&str) -> Result<Vec<f32>>,
    clock: Clock,
    keep_going: &dyn Fn() -> bool,
) -> Result<Report> {
    let mut report = Report::default();
    let mut total_wer = 0.0;
    let vocabulary = store.vocabulary();
    for dictation in store.pending_review(settings.teacher.batch)? {
        if !keep_going() {
            break;
        }
        let Ok(samples) = load_audio(&dictation.audio) else {
            store.skip_review(dictation.id, clock)?;
            report.skipped += 1;
            continue;
        };
        let trimmed = crate::asr::isolate(recognizer, &samples)?;
        if trimmed.samples.is_empty() {
            store.skip_review(dictation.id, clock)?;
            report.skipped += 1;
            continue;
        }
        let heard = strip_tags(&recognizer.transcribe(
            &trimmed.samples,
            &Hint {
                language: &settings.speech.language,
                vocabulary: &vocabulary,
                previous: "",
            },
        )?);
        let score = wer(&heard, &dictation.raw);
        let target = Target {
            app: dictation.app.clone(),
            process: dictation.process.clone(),
            title: dictation.title.clone(),
        };
        // Commands are instructions, not text: only their recognition is reviewed.
        let ideal = if dictation.command {
            String::new()
        } else {
            // The teacher always rewrites, however short the dictation.
            let mut strict = settings.clone();
            strict.rewrite.min_words = 0;
            strict.rewrite.enabled = true;
            strict.press_enter = false;
            compose(&heard, &target, dictation.category, &strict, store, rewriter)
                .map(|c| c.text)
                .unwrap_or_default()
        };
        store.save_review(dictation.id, &heard, &ideal, score, clock)?;
        report.reviewed += 1;
        total_wer += score;
        let agreed = wer(&heard, &dictation.raw).max(wer(&dictation.raw, &heard)) <= 0.4;
        if agreed {
            let learner = Learner {
                store,
                settings,
                clock,
                student: &dictation.raw,
                written: &dictation.raw,
                heard: &dictation.heard,
            };
            learner.take(corrections(&dictation.raw, &heard), "teacher", &mut report)?;
            if settings.auto_learn {
                // Shared recognition is independent evidence of the spelling.
                // Vocabulary biases capable recognisers but never fuzzy-rewrites
                // ordinary words in the formatter.
                for term in notable_terms(&heard) {
                    if words(&dictation.raw)
                        .iter()
                        .any(|word| normalize(word) == normalize(&term))
                    {
                        store.add_word("", &term, "teacher", clock)?;
                    }
                }
            }
        }
        // What the user typed over it outranks the teacher's opinion.
        let trusted = dictation.edited.is_some();
        let safe = agreed && plausible_example(&heard, &ideal) && plausible_example(&dictation.raw, &ideal);
        let gold = dictation.edited.clone().unwrap_or(ideal);
        if !dictation.command && (trusted || safe) && !gold.is_empty() && !same_words(&gold, &dictation.text) {
            store.add_example(dictation.category, &dictation.raw, &gold, clock)?;
            report.examples += 1;
        }
    }
    report.average_wer = (report.reviewed > 0).then(|| total_wer / report.reviewed as f64);
    Ok(report)
}

fn plausible_example(raw: &str, ideal: &str) -> bool {
    let (before, after) = (words(raw).len(), words(ideal).len());
    let spoken: Vec<String> = words(raw).into_iter().map(normalize).collect();
    let kept = words(ideal)
        .iter()
        .filter(|word| spoken.contains(&normalize(word)))
        .count();
    after * 2 >= before && after <= before * 3 / 2 + 2 && kept * 2 >= after && vet_cleanup(raw, ideal).is_some()
}

/// Whether tonight's review should start: after the set hour, once a day.
pub fn due(settings: &Settings, last_run: Option<i64>, clock: Clock) -> bool {
    let local = |time: i64| time + clock.offset_min as i64 * 60;
    let today = local(clock.now).div_euclid(86_400);
    let hour = local(clock.now).rem_euclid(86_400) / 3600;
    settings.teacher.enabled
        && hour >= settings.teacher.hour as i64
        && last_run.is_none_or(|run| local(run).div_euclid(86_400) < today)
}

/// Reviewed dictations as JSON Lines, for fine-tuning a speech or cleanup
/// model elsewhere: the recording, what each model heard and the ideal text.
pub fn export(dictations: &[Dictation]) -> String {
    let mut out = String::new();
    for d in dictations
        .iter()
        .filter(|d| d.teacher_raw.is_some() && !d.audio.is_empty())
    {
        let line = serde_json::json!({
            "audio": d.audio,
            "heard": d.raw,
            "teacher_heard": d.teacher_raw,
            "typed": d.text,
            "ideal": if d.command { None } else { d.edited.as_ref().or(d.teacher_text.as_ref()) },
            "command": d.command,
            "corrected_by_user": d.edited.is_some(),
            "app": d.app,
            "category": d.category,
        });
        out.push_str(&line.to_string());
        out.push('\n');
    }
    out
}

#[cfg(test)]
#[path = "../tests/unit/teacher.rs"]
mod tests;
