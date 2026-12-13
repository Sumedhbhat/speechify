use super::cuts::MS;
use super::live::Live;
use crate::asr::{is_phantom, strip_tags, Heard, Hint, Recognizer};
use crate::audio::{self, Trimmed};
use crate::job::Job;
use crate::trace::{self, Detail, Stage};
use crate::Result;
use std::ops::Range;

pub(super) type Answer = (String, Vec<Heard>);

#[derive(Debug)]
pub(super) struct PendingRecognition {
    pub(super) job: Job<Answer>,
    pub(super) cut: usize,
    pub(super) speech_ms: u64,
}

impl Live {
    #[tracing::instrument(name = "scan", skip_all, fields(audio_ms = pending.len() / MS))]
    pub(super) fn find_cut(&mut self, pending: &[f32], recognizer: &mut dyn Recognizer) -> Result<Option<usize>> {
        let Some(loud) = audio::normalize(pending) else { return Ok(None) };
        let Some(found) = recognizer.detect(&loud, audio::DETECTION.threshold) else {
            self.no_voice_detector = true;
            return Ok(None);
        };
        let regions = found?;
        let Some(last) = regions.last() else { return Ok(None) };
        let cuts = &self.cuts;
        let mut gaps: Vec<Range<usize>> = regions.windows(2).map(|pair| pair[0].end..pair[1].start).collect();
        if pending.len() >= last.end + cuts.settled {
            gaps.push(last.end..pending.len());
        }
        let middle = |gap: &Range<usize>| gap.start + gap.len() / 2;
        let shortest = cuts.min_piece.max(self.last_recognition_ms as usize * 2 * MS);
        let usable = |gap: &&Range<usize>| middle(gap) >= shortest;
        if let Some(gap) = gaps.iter().filter(|gap| gap.len() >= cuts.pause).rfind(usable) {
            return Ok(Some(middle(gap)));
        }
        if pending.len() >= cuts.max_piece {
            let longest = gaps.iter().filter(usable).max_by_key(|gap| gap.len());
            return Ok(longest.map(middle));
        }
        Ok(None)
    }

    pub(super) fn recognize_trimmed_audio(
        &mut self,
        trimmed: Trimmed,
        recognizer: &mut dyn Recognizer,
        hint: &Hint,
    ) -> Result<()> {
        if trimmed.samples.is_empty() {
            return Ok(());
        }
        let previous = self.pieces.join(" ");
        let hint = Hint {
            previous: &previous,
            ..*hint
        };
        let raw = piece(trimmed.speech_ms, || recognizer.transcribe(&trimmed.samples, &hint))?;
        self.record(&raw, recognizer.heard(), trimmed.speech_ms);
        Ok(())
    }

    pub(super) fn launch(
        &self,
        mut recognizer: Box<dyn Recognizer + Send>,
        samples: Vec<f32>,
        speech_ms: u64,
        hint: &Hint,
    ) -> Job<Answer> {
        let language = hint.language.to_string();
        let vocabulary = hint.vocabulary.to_vec();
        let previous = self.pieces.join(" ");
        Job::start(move |stop| {
            let hint = Hint {
                language: &language,
                vocabulary: &vocabulary,
                previous: &previous,
            };
            let raw = piece(speech_ms, || recognizer.transcribe_until(&samples, &hint, stop))?;
            Ok((raw, recognizer.heard()))
        })
    }

    pub(super) fn record_piece_result(&mut self, cut: usize, speech_ms: u64, answer: Result<Answer>) -> Result<()> {
        let (raw, heard) = answer?;
        self.record(&raw, heard, speech_ms);
        self.consumed_samples += cut;
        Ok(())
    }

    pub(super) fn record(&mut self, raw: &str, heard: Vec<Heard>, speech_ms: u64) {
        let raw = strip_tags(raw);
        let took = self.trace.latest(Stage::Piece).map(|took| took.as_millis() as u64);
        self.last_recognition_ms = took.unwrap_or(self.last_recognition_ms);
        self.detected_speech = true;
        self.recognized_piece_count += 1;
        self.speech_ms += speech_ms;
        if !raw.is_empty() && !is_phantom(&raw, speech_ms) {
            self.heard.extend(heard);
            self.pieces.push(raw);
        }
    }
}

#[tracing::instrument(name = "piece", skip_all, fields(audio_ms = speech_ms, words))]
fn piece(speech_ms: u64, transcribe: impl FnOnce() -> Result<String>) -> Result<String> {
    let raw = transcribe()?;
    trace::detail(Detail {
        words: trace::words(&strip_tags(&raw)),
        ..Detail::default()
    });
    Ok(raw)
}
