use super::cuts::MS;
use super::live::Live;
use crate::asr::{is_phantom, strip_tags, Heard, Hint, Recognizer};
use crate::audio::{self, Trimmed};
use crate::job::Job;
use crate::trace::{self, Detail, Stage};
use crate::Result;
use std::ops::Range;
use std::time::{Duration, Instant};

pub(super) type Answer = (String, Vec<Heard>, Instant, Duration);

#[derive(Debug)]
pub(super) struct PendingRecognition {
    pub(super) job: Job<Answer>,
    pub(super) cut: usize,
    pub(super) speech_ms: u64,
}

impl Live {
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
        // Someone talking without a real pause: rather than let the piece
        // grow without end, end it at the longest silence there is.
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
        let started = Instant::now();
        let raw = recognizer.transcribe(
            &trimmed.samples,
            &Hint {
                previous: &previous,
                ..*hint
            },
        )?;
        self.record(&raw, recognizer.heard(), trimmed.speech_ms, started, started.elapsed());
        Ok(())
    }

    pub(super) fn launch(
        &self,
        mut recognizer: Box<dyn Recognizer + Send>,
        samples: Vec<f32>,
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
            let started = Instant::now();
            let raw = recognizer.transcribe_until(&samples, &hint, stop)?;
            Ok((raw, recognizer.heard(), started, started.elapsed()))
        })
    }

    pub(super) fn record_piece_result(&mut self, cut: usize, speech_ms: u64, answer: Result<Answer>) -> Result<()> {
        let (raw, heard, start, took) = answer?;
        self.record(&raw, heard, speech_ms, start, took);
        self.consumed_samples += cut;
        Ok(())
    }

    pub(super) fn record(&mut self, raw: &str, heard: Vec<Heard>, speech_ms: u64, start: Instant, took: Duration) {
        let raw = strip_tags(raw);
        let detail = Detail {
            audio_ms: Some(speech_ms as u32),
            words: trace::words(&raw),
            ..Detail::default()
        };
        self.mark(Stage::Piece, start, took, detail);
        self.last_recognition_ms = took.as_millis() as u64;
        self.detected_speech = true;
        self.recognized_piece_count += 1;
        self.speech_ms += speech_ms;
        if !raw.is_empty() && !is_phantom(&raw, speech_ms) {
            self.heard.extend(heard);
            self.pieces.push(raw);
        }
    }
}
