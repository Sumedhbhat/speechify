use super::cuts::{BEHIND_MS, FEED_MS, MS};
use super::live::Live;
use super::transcript::Transcript;
use crate::asr::{is_phantom, strip_tags, Hint, Recognizer, Streamed};
use crate::audio;
use crate::job::Job;
use crate::trace::{Detail, Stage};
use crate::Result;
use std::ops::Range;
use std::time::{Duration, Instant};

type StreamResult = (Streamed, u64, Instant, Duration);

#[derive(Debug, Default)]
pub(super) struct Stream {
    pub(super) started: bool,
    /// The model has answered a feed, so how far behind it is means something
    /// (the first feed also warms the model up).
    answered: bool,
    pub(super) broken: bool,
    settled: String,
    handed: usize,
    feeding: Option<(Job<StreamResult>, usize)>,
}

impl Live {
    pub(super) fn feed_stream_if_ready(
        &mut self,
        pending: &[f32],
        recognizer: &mut dyn Recognizer,
        hint: &Hint,
    ) -> Result<bool> {
        let stream = self.stream.as_mut().expect("a stream");
        if let Some((job, length)) = &stream.feeding {
            let Some(answer) = job.poll() else {
                stream.keep_up(pending.len());
                return Ok(false);
            };
            // Lag is judged only once what the model has finished is counted.
            let length = *length;
            stream.feeding = None;
            let settled = self.record_stream_result(length, answer);
            let stream = self.stream.as_mut().expect("a stream");
            stream.keep_up(pending.len().saturating_sub(length));
            return settled;
        }
        stream.keep_up(pending.len());
        if stream.broken || pending.len() < FEED_MS * MS || recognizer.busy() {
            return Ok(false);
        }
        let begin = !stream.started;
        stream.started = true;
        let length = pending.len();
        match recognizer.share() {
            Some(mut shared) => {
                let samples = pending.to_vec();
                let language = hint.language.to_string();
                let job = Job::start(move |stop| {
                    // A feed cancelled before it began starts no stream.
                    if begin {
                        let hint = Hint {
                            language: &language,
                            ..Hint::default()
                        };
                        shared.stream_start(&hint, stop)?;
                    }
                    feed(shared.as_mut(), &samples, stop)
                });
                self.stream.as_mut().expect("a stream").feeding = Some((job, length));
                Ok(false)
            }
            None => {
                let stop = std::sync::atomic::AtomicBool::new(false);
                let answer = if begin { recognizer.stream_start(hint, &stop) } else { Ok(()) }
                    .and_then(|()| feed(recognizer, pending, &stop));
                self.record_stream_result(length, answer)
            }
        }
    }

    fn record_stream_result(&mut self, length: usize, answer: Result<StreamResult>) -> Result<bool> {
        let (streamed, speech_ms, start, took) = match answer {
            Ok(answer) => answer,
            Err(error) => {
                self.stream.as_mut().expect("a stream").broken = true;
                return Err(error);
            }
        };
        let detail = Detail {
            audio_ms: Some((length / MS) as u32),
            ..Detail::default()
        };
        self.mark(Stage::Feed, start, took, detail);
        let stream = self.stream.as_mut().expect("a stream");
        self.consumed_samples += length;
        self.speech_ms += speech_ms;
        stream.answered = true;
        stream.settled = streamed.settled;
        let Some(end) = sentences_end(&stream.settled, stream.handed) else { return Ok(false) };
        let piece = stream.settled[stream.handed..end].trim().to_string();
        stream.handed = end;
        self.pieces.push(piece);
        Ok(true)
    }

    pub(super) fn end_stream(
        &mut self,
        recording: &[f32],
        recognizer: &mut dyn Recognizer,
        hint: &Hint,
    ) -> Result<Option<Transcript>> {
        let stop = std::sync::atomic::AtomicBool::new(false);
        let mut stream = self.stream.take().expect("a stream");
        let finished = stream.feeding.as_ref().and_then(|(job, _)| job.poll());
        if finished.is_none() {
            stream.keep_up(recording.len().saturating_sub(self.consumed_samples));
        }
        if let Some((job, length)) = stream.feeding.take() {
            self.stream = Some(stream);
            let _ = self.record_stream_result(length, finished.unwrap_or_else(|| job.wait()));
            stream = self.stream.take().expect("a stream");
            stream.keep_up(recording.len().saturating_sub(self.consumed_samples));
        }
        let rest = &recording[self.consumed_samples.min(recording.len())..];
        let ended = if stream.broken {
            Err(String::new())
        } else {
            feed(recognizer, rest, &stop).and_then(|(_, speech_ms, start, took)| {
                let detail = Detail {
                    audio_ms: Some((rest.len() / MS) as u32),
                    ..Detail::default()
                };
                self.mark(Stage::Feed, start, took, detail);
                self.speech_ms += speech_ms;
                let started = Instant::now();
                let ended = recognizer.stream_end(&stop);
                self.mark(Stage::Piece, started, started.elapsed(), Detail::default());
                ended
            })
        };
        let Ok(ended) = ended else {
            let handed = !self.pieces.is_empty();
            let (spans, steps) = (self.take_spans(), self.take_steps());
            *self = Live::with_previous_recognition_time(self.last_recognition_ms);
            self.spans = spans;
            self.steps = steps;
            let trimmed = self.isolate(recognizer, recording)?;
            self.recognize_trimmed_audio(trimmed, recognizer, hint)?;
            return Ok(self.detected_speech.then(|| Transcript {
                raw: self.pieces.join(" "),
                speech_ms: self.speech_ms,
                heard: std::mem::take(&mut self.heard),
                pieces: 1,
                parts: std::mem::take(&mut self.pieces),
                revised: handed,
            }));
        };
        self.consumed_samples = recording.len();
        let raw = strip_tags(ended.full.trim());
        if self.speech_ms == 0 && raw.is_empty() {
            return Ok(None);
        }
        let raw = if is_phantom(&raw, self.speech_ms) { String::new() } else { raw };
        let handed = stream.settled[..stream.handed.min(stream.settled.len())].trim();
        // The sentences handed out must still be whole sentences of the final
        // text: "Hello." does not begin "Hello... there".
        let revised = !handed.is_empty()
            && !raw
                .strip_prefix(handed)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
        let mut parts = std::mem::take(&mut self.pieces);
        if revised {
            parts = vec![raw.clone()];
        } else if !raw[handed.len()..].trim().is_empty() {
            parts.push(raw[handed.len()..].trim().to_string());
        }
        parts.retain(|part| !part.is_empty());
        Ok(Some(Transcript {
            raw,
            speech_ms: self.speech_ms,
            heard: recognizer.heard(),
            pieces: 1,
            parts,
            revised,
        }))
    }
}

impl Stream {
    fn keep_up(&mut self, behind: usize) {
        if self.answered && behind > BEHIND_MS * MS {
            self.broken = true;
            self.feeding = None;
        }
    }
}

fn feed(recognizer: &mut dyn Recognizer, audio: &[f32], stop: &std::sync::atomic::AtomicBool) -> Result<StreamResult> {
    let started = Instant::now();
    let speech = match audio::normalize(audio) {
        None => 0,
        Some(loud) => match recognizer.detect(&loud, audio::DETECTION.threshold) {
            Some(found) => found?.iter().map(Range::len).sum::<usize>(),
            None => audio.len(),
        },
    };
    let streamed = recognizer.stream_feed(audio, stop)?;
    Ok((streamed, (speech / MS) as u64, started, started.elapsed()))
}

/// Where the last whole sentence in `text` after byte `from` ends: just
/// after its full stop, question or exclamation mark, once the next word
/// has begun, so the sentence cannot still be going on.
#[cfg_attr(feature = "fakes", visibility::make(pub))]
fn sentences_end(text: &str, from: usize) -> Option<usize> {
    let tail = text.get(from..)?;
    let bytes = tail.as_bytes();
    (1..bytes.len())
        .rev()
        .find(|&i| matches!(bytes[i - 1], b'.' | b'?' | b'!') && bytes[i].is_ascii_whitespace())
        .map(|i| from + i)
}
