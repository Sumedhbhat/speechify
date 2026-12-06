use super::cuts::{Cuts, MS};
use super::pieces::PendingRecognition;
use super::stream::Stream;
use super::transcript::Transcript;
use crate::asr::{Heard, Hint, Recognizer};
use crate::audio::Trimmed;
use crate::pipeline::audio::isolate_speech;
use crate::pipeline::record::StepRun;
use crate::trace::{Detail, Stage, Timed};
use crate::Result;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct Live {
    pub(super) cuts: Cuts,
    pub(super) consumed_samples: usize,
    pub(super) last_pause_check_samples: usize,
    pub(super) pieces: Vec<String>,
    pub(super) speech_ms: u64,
    pub(super) heard: Vec<Heard>,
    pub(super) detected_speech: bool,
    pub(super) recognized_piece_count: usize,
    pub(super) no_voice_detector: bool,
    pub(super) last_recognition_ms: u64,
    /// The piece being recognised elsewhere, if any. Dropping it, as a
    /// cancel does, tells the recogniser to stop.
    pub(super) pending_recognition: Option<PendingRecognition>,
    pub(super) stream: Option<Stream>,
    pub(super) spans: Vec<Timed>,
    pub(super) steps: Vec<StepRun>,
}

impl Live {
    pub fn new(cuts: Cuts) -> Live {
        Live {
            cuts,
            ..Live::default()
        }
    }

    /// A recording for a recogniser that took `last_recognition_ms` for its last piece.
    /// A piece is never shorter than twice that, so recognising early can
    /// never fall behind the speaker: on a slow machine (Whisper without a
    /// graphics card spends half a minute on any piece) a short dictation is
    /// recognised in one go at the end, as before.
    pub fn with_previous_recognition_time(last_recognition_ms: u64) -> Live {
        Live {
            last_recognition_ms,
            ..Live::default()
        }
    }

    /// How long the last piece with speech took to recognise. A piece of
    /// silence is not recognised and leaves this as it was.
    pub fn last_recognition_ms(&self) -> u64 {
        self.last_recognition_ms
    }

    pub fn consumed_samples(&self) -> usize {
        self.consumed_samples
    }

    /// Whether `advance` can do anything: false once the recogniser turned
    /// out to have no voice detector, or a stream was given up, so the
    /// caller need not fetch audio.
    pub fn listening(&self) -> bool {
        !self.no_voice_detector && !self.stream.as_ref().is_some_and(|stream| stream.broken)
    }

    pub fn pieces(&self) -> &[String] {
        &self.pieces
    }

    pub fn take_spans(&mut self) -> Vec<Timed> {
        std::mem::take(&mut self.spans)
    }

    pub fn take_steps(&mut self) -> Vec<StepRun> {
        std::mem::take(&mut self.steps)
    }

    pub(super) fn mark(&mut self, stage: Stage, start: Instant, took: Duration, detail: Detail) {
        let chunk = self.spans.iter().filter(|span| span.stage == stage).count() as u32;
        self.spans.push(Timed {
            stage,
            start,
            took,
            detail: Detail {
                chunk: Some(chunk),
                ..detail
            },
        });
    }

    pub(super) fn isolate(&mut self, recognizer: &mut dyn Recognizer, audio: &[f32]) -> Result<Trimmed> {
        let started = Instant::now();
        let trimmed = isolate_speech(recognizer, audio, &mut self.steps)?;
        let detail = Detail {
            audio_ms: Some((audio.len() / MS) as u32),
            ..Detail::default()
        };
        self.mark(Stage::Detect, started, started.elapsed(), detail);
        Ok(trimmed)
    }

    /// Recognises the finished part of what has been recorded so far, if a
    /// pause ends it. `pending` is the recording from `consumed_samples()` on. Returns
    /// whether a piece was recognised. On an error nothing is lost: the same
    /// audio is tried again later, at the latest when the recording ends.
    ///
    /// When the recogniser can be shared, the piece is recognised on a
    /// thread of its own and this returns at once; a later call collects
    /// the words and returns true then.
    pub fn advance(&mut self, pending: &[f32], recognizer: &mut dyn Recognizer, hint: &Hint) -> Result<bool> {
        if self.stream.is_none() && self.consumed_samples == 0 && recognizer.streams() {
            self.stream = Some(Stream::default());
        }
        if self.stream.is_some() {
            return self.feed_stream_if_ready(pending, recognizer, hint);
        }
        if let Some(pending_recognition) = &self.pending_recognition {
            let Some(answer) = pending_recognition.job.poll() else { return Ok(false) };
            let PendingRecognition { cut, speech_ms, .. } = self.pending_recognition.take().expect("a piece in flight");
            return self.record_piece_result(cut, speech_ms, answer).map(|()| true);
        }
        let length = self.consumed_samples + pending.len();
        let shortest = self.cuts.min_piece.max(self.last_recognition_ms as usize * 2 * MS);
        // A piece a cancelled recording left behind may still be finishing:
        // looking now would wait for it.
        if self.no_voice_detector
            || length < self.last_pause_check_samples + self.cuts.look_every
            || pending.len() < shortest
            || recognizer.busy()
        {
            return Ok(false);
        }
        self.last_pause_check_samples = length;
        let scanning = Instant::now();
        let found = self.find_cut(pending, recognizer);
        let detail = Detail {
            audio_ms: Some((pending.len() / MS) as u32),
            ..Detail::default()
        };
        self.mark(Stage::Scan, scanning, scanning.elapsed(), detail);
        let Some(cut) = found? else { return Ok(false) };
        let trimmed = self.isolate(recognizer, &pending[..cut])?;
        let shared = if trimmed.samples.is_empty() { None } else { recognizer.share() };
        if let Some(shared) = shared {
            let job = self.launch(shared, trimmed.samples, hint);
            let speech_ms = trimmed.speech_ms;
            self.pending_recognition = Some(PendingRecognition { job, cut, speech_ms });
            return Ok(false);
        }
        self.recognize_trimmed_audio(trimmed, recognizer, hint)?;
        self.consumed_samples += cut;
        Ok(true)
    }

    pub fn finish(
        &mut self,
        recording: &[f32],
        recognizer: &mut dyn Recognizer,
        hint: &Hint,
    ) -> Result<Option<Transcript>> {
        if self.stream.as_ref().is_some_and(|stream| stream.started) {
            return self.end_stream(recording, recognizer, hint);
        }
        if let Some(PendingRecognition { job, cut, speech_ms }) = self.pending_recognition.take() {
            let _ = self.record_piece_result(cut, speech_ms, job.wait());
        }
        let rest = &recording[self.consumed_samples.min(recording.len())..];
        let trimmed = self.isolate(recognizer, rest)?;
        self.recognize_trimmed_audio(trimmed, recognizer, hint)?;
        Ok(self.detected_speech.then(|| Transcript {
            raw: self.pieces.join(" "),
            speech_ms: self.speech_ms,
            heard: std::mem::take(&mut self.heard),
            pieces: self.recognized_piece_count,
            parts: std::mem::take(&mut self.pieces),
            revised: false,
        }))
    }
}

#[cfg(feature = "fakes")]
impl Live {
    pub fn spans(&self) -> &[Timed] {
        &self.spans
    }
    pub fn last_pause_check_samples(&self) -> usize {
        self.last_pause_check_samples
    }
    pub fn forget_last_pause_check(&mut self) {
        self.last_pause_check_samples = 0;
    }
    pub fn has_pending_recognition(&self) -> bool {
        self.pending_recognition.is_some()
    }
}
