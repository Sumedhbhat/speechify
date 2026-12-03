//! Recognising a recording while it is still being made.
//!
//! Waiting for the whole recording before recognising any of it makes the
//! wait after a long dictation grow with its length. Instead, whenever the
//! speaker pauses, everything up to the pause is recognised straight away,
//! while they go on talking. When they stop, only the words since the last
//! pause are left, so the wait stays about the same however long they spoke.
//!
//! Pieces end only in pauses the voice detector found, never inside a word.
//! A recogniser without a detector gets the whole recording at the end, as
//! before.
//!
//! A recogniser that can work on a thread of its own recognises each piece
//! there, so a key release or a cancel never waits for a piece to finish:
//! a cancel drops it, and a release waits only for the words it needs.
//!
//! A model made to stream (Parakeet Unified, say) needs no pauses: it is
//! given the audio as it arrives and settles the text as it goes. When the
//! speaker stops, only the last second or so is left for it.

use crate::asr::{is_phantom, isolate, strip_tags, Heard, Hint, Recognizer, Streamed};
use crate::audio::{self, Trimmed, RATE};
use crate::job::Job;
use crate::trace::{self, Detail, Stage, Timed};
use crate::Result;
use std::ops::Range;
use std::time::{Duration, Instant};

const MS: usize = RATE as usize / 1000;
/// Pieces are at least this long: the recogniser does better with some context.
pub const MIN_PIECE_MS: usize = 3_000;
/// A silence at least this long between two stretches of speech can end a piece.
pub const PAUSE_MS: usize = 400;
/// Speech counts as finished once this much silence follows it.
pub const SETTLED_MS: usize = 700;
/// How much new audio arrives between looks for a pause.
pub const LOOK_EVERY_MS: usize = 400;
/// A piece longer than this ends at its longest silence, however short.
pub const MAX_PIECE_MS: usize = 20_000;
/// A streaming model is given new audio once this much has arrived.
pub const FEED_MS: usize = 480;
/// A streaming model this far behind the speaker cannot keep up (a laptop
/// CPU, say): it is given up, and the recording recognised in one go at the
/// end, rather than make the user wait for it to catch up.
pub const BEHIND_MS: usize = 4_000;

/// Where a piece may end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cuts {
    pub min_piece: usize,
    pub pause: usize,
    pub settled: usize,
    pub look_every: usize,
    pub max_piece: usize,
}

impl Default for Cuts {
    fn default() -> Cuts {
        Cuts {
            min_piece: MIN_PIECE_MS * MS,
            pause: PAUSE_MS * MS,
            settled: SETTLED_MS * MS,
            look_every: LOOK_EVERY_MS * MS,
            max_piece: MAX_PIECE_MS * MS,
        }
    }
}

/// What was recognised in a whole recording.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Transcript {
    pub raw: String,
    /// Time spent speaking.
    pub speech_ms: u64,
    pub heard: Vec<Heard>,
    /// How many pieces the recording was recognised in.
    pub pieces: usize,
    /// The words of each piece that had any, in order; `raw` joins them.
    pub parts: Vec<String>,
    /// The pieces handed out while recording are not the start of `raw`:
    /// a streaming model changed its mind about them, or failed and the
    /// whole recording was recognised again.
    pub revised: bool,
}

/// A piece being recognised on a thread of its own: its words, what the
/// recogniser made of each, and how long it took.
type Answer = (String, Vec<Heard>, Instant, Duration);

#[derive(Debug)]
struct Flight {
    job: Job<Answer>,
    /// Where the piece ends, counted from `done`.
    cut: usize,
    speech_ms: u64,
}

/// A recording being recognised piece by piece.
#[derive(Debug, Default)]
pub struct Live {
    cuts: Cuts,
    /// Samples at the start of the recording already recognised.
    done: usize,
    /// The recording's length the last time a pause was looked for.
    looked: usize,
    pieces: Vec<String>,
    speech_ms: u64,
    heard: Vec<Heard>,
    /// Some piece had speech in it, even if nothing came of it.
    spoke: bool,
    /// Pieces recognised, including those that came to nothing.
    taken: usize,
    /// The recogniser has no voice detector, so nothing ends early.
    blind: bool,
    /// How long the last piece took to recognise, in milliseconds.
    cost_ms: u64,
    /// The piece being recognised elsewhere, if any. Dropping it, as a
    /// cancel does, tells the recogniser to stop.
    flight: Option<Flight>,
    /// Set when the recogniser is a model made to stream.
    stream: Option<Stream>,
    spans: Vec<Timed>,
}

/// What a streaming model gives back for some audio: its text, and how
/// much of that audio was speech.
type Fed = (Streamed, u64, Instant, Duration);

/// A recording given to a model made to stream, as it is made.
#[derive(Debug, Default)]
struct Stream {
    /// The model accepted the start of the stream.
    started: bool,
    /// The model has answered a feed, so how far behind it is means something
    /// (the first feed also warms the model up).
    answered: bool,
    /// Something went wrong: the whole recording is recognised at the end.
    broken: bool,
    /// The text the model has settled on so far.
    settled: String,
    /// How much of `settled` has been handed out as pieces.
    handed: usize,
    /// Audio being fed on a thread of its own, and how long it is.
    feeding: Option<(Job<Fed>, usize)>,
}

impl Live {
    pub fn new(cuts: Cuts) -> Live {
        Live {
            cuts,
            ..Live::default()
        }
    }

    /// A recording for a recogniser that took `cost_ms` for its last piece.
    /// A piece is never shorter than twice that, so recognising early can
    /// never fall behind the speaker: on a slow machine (Whisper without a
    /// graphics card spends half a minute on any piece) a short dictation is
    /// recognised in one go at the end, as before.
    pub fn costing(cost_ms: u64) -> Live {
        Live {
            cost_ms,
            ..Live::default()
        }
    }

    /// How long the last piece with speech took to recognise. A piece of
    /// silence is not recognised and leaves this as it was.
    pub fn cost_ms(&self) -> u64 {
        self.cost_ms
    }

    /// Samples at the start of the recording already recognised. The next
    /// call to `advance` wants the recording from here on.
    pub fn done(&self) -> usize {
        self.done
    }

    /// Whether `advance` can do anything: false once the recogniser turned
    /// out to have no voice detector, or a stream was given up, so the
    /// caller need not fetch audio.
    pub fn listening(&self) -> bool {
        !self.blind && !self.stream.as_ref().is_some_and(|stream| stream.broken)
    }

    /// The words recognised so far, piece by piece.
    pub fn pieces(&self) -> &[String] {
        &self.pieces
    }

    pub fn take_spans(&mut self) -> Vec<Timed> {
        std::mem::take(&mut self.spans)
    }

    fn mark(&mut self, stage: Stage, start: Instant, took: Duration, detail: Detail) {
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

    fn isolate(&mut self, recognizer: &mut dyn Recognizer, audio: &[f32]) -> Result<Trimmed> {
        let started = Instant::now();
        let trimmed = isolate(recognizer, audio)?;
        let detail = Detail {
            audio_ms: Some((audio.len() / MS) as u32),
            ..Detail::default()
        };
        self.mark(Stage::Detect, started, started.elapsed(), detail);
        Ok(trimmed)
    }

    /// Recognises the finished part of what has been recorded so far, if a
    /// pause ends it. `pending` is the recording from `done()` on. Returns
    /// whether a piece was recognised. On an error nothing is lost: the same
    /// audio is tried again later, at the latest when the recording ends.
    ///
    /// When the recogniser can be shared, the piece is recognised on a
    /// thread of its own and this returns at once; a later call collects
    /// the words and returns true then.
    pub fn advance(&mut self, pending: &[f32], recognizer: &mut dyn Recognizer, hint: &Hint) -> Result<bool> {
        if self.stream.is_none() && self.done == 0 && recognizer.streams() {
            self.stream = Some(Stream::default());
        }
        if self.stream.is_some() {
            return self.flow(pending, recognizer, hint);
        }
        if let Some(flight) = &self.flight {
            let Some(answer) = flight.job.poll() else { return Ok(false) };
            let Flight { cut, speech_ms, .. } = self.flight.take().expect("a piece in flight");
            return self.land(cut, speech_ms, answer).map(|()| true);
        }
        let length = self.done + pending.len();
        let shortest = self.cuts.min_piece.max(self.cost_ms as usize * 2 * MS);
        // A piece a cancelled recording left behind may still be finishing:
        // looking now would wait for it.
        if self.blind || length < self.looked + self.cuts.look_every || pending.len() < shortest || recognizer.busy() {
            return Ok(false);
        }
        self.looked = length;
        let scanning = Instant::now();
        let found = self.find_cut(pending, recognizer);
        let detail = Detail {
            audio_ms: Some((pending.len() / MS) as u32),
            ..Detail::default()
        };
        self.mark(Stage::Scan, scanning, scanning.elapsed(), detail);
        let Some(cut) = found? else { return Ok(false) };
        let trimmed = self.isolate(recognizer, &pending[..cut])?;
        // Silence needs no recogniser.
        let shared = if trimmed.samples.is_empty() { None } else { recognizer.share() };
        if let Some(shared) = shared {
            let job = self.launch(shared, trimmed.samples, hint);
            let speech_ms = trimmed.speech_ms;
            self.flight = Some(Flight { job, cut, speech_ms });
            return Ok(false);
        }
        self.take(trimmed, recognizer, hint)?;
        self.done += cut;
        Ok(true)
    }

    /// Recognises what is left of `recording`, the whole of it, and returns
    /// the transcript, or `None` when there was no speech in it at all.
    /// The recording is left behind, so `cost_ms` can still be read.
    pub fn finish(
        &mut self,
        recording: &[f32],
        recognizer: &mut dyn Recognizer,
        hint: &Hint,
    ) -> Result<Option<Transcript>> {
        if self.stream.as_ref().is_some_and(|stream| stream.started) {
            return self.end_stream(recording, recognizer, hint);
        }
        if let Some(Flight { job, cut, speech_ms }) = self.flight.take() {
            // A piece that failed is simply recognised again with the rest.
            let _ = self.land(cut, speech_ms, job.wait());
        }
        let rest = &recording[self.done.min(recording.len())..];
        let trimmed = self.isolate(recognizer, rest)?;
        self.take(trimmed, recognizer, hint)?;
        Ok(self.spoke.then(|| Transcript {
            raw: self.pieces.join(" "),
            speech_ms: self.speech_ms,
            heard: std::mem::take(&mut self.heard),
            pieces: self.taken,
            parts: std::mem::take(&mut self.pieces),
            revised: false,
        }))
    }

    /// Gives a streaming model the audio recorded since it was last fed.
    /// Returns whether new sentences were settled.
    fn flow(&mut self, pending: &[f32], recognizer: &mut dyn Recognizer, hint: &Hint) -> Result<bool> {
        let stream = self.stream.as_mut().expect("a stream");
        if let Some((job, length)) = &stream.feeding {
            let Some(answer) = job.poll() else {
                stream.keep_up(pending.len());
                return Ok(false);
            };
            // Lag is judged only once what the model has finished is counted.
            let length = *length;
            stream.feeding = None;
            let settled = self.fed(length, answer);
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
                self.fed(length, answer)
            }
        }
    }

    /// Takes in what the model made of `length` more samples, and hands out
    /// any sentences it has settled. On an error the stream is given up,
    /// and the whole recording is recognised when it ends.
    fn fed(&mut self, length: usize, answer: Result<Fed>) -> Result<bool> {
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
        self.done += length;
        self.speech_ms += speech_ms;
        stream.answered = true;
        stream.settled = streamed.settled;
        let Some(end) = sentences_end(&stream.settled, stream.handed) else { return Ok(false) };
        let piece = stream.settled[stream.handed..end].trim().to_string();
        stream.handed = end;
        self.pieces.push(piece);
        Ok(true)
    }

    /// Ends the stream with the rest of `recording` and returns all of its
    /// text. When the stream broke, the whole recording is recognised again
    /// from the start instead.
    fn end_stream(
        &mut self,
        recording: &[f32],
        recognizer: &mut dyn Recognizer,
        hint: &Hint,
    ) -> Result<Option<Transcript>> {
        let stop = std::sync::atomic::AtomicBool::new(false);
        let mut stream = self.stream.take().expect("a stream");
        // A feed that has finished is counted before the lag is judged.
        let finished = stream.feeding.as_ref().and_then(|(job, _)| job.poll());
        if finished.is_none() {
            stream.keep_up(recording.len().saturating_sub(self.done));
        }
        if let Some((job, length)) = stream.feeding.take() {
            self.stream = Some(stream);
            let _ = self.fed(length, finished.unwrap_or_else(|| job.wait()));
            stream = self.stream.take().expect("a stream");
            // Now that it has answered, see whether the model kept up.
            stream.keep_up(recording.len().saturating_sub(self.done));
        }
        let rest = &recording[self.done.min(recording.len())..];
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
            // Start again, as if nothing had been streamed.
            let handed = !self.pieces.is_empty();
            let spans = self.take_spans();
            *self = Live::costing(self.cost_ms);
            self.spans = spans;
            let trimmed = self.isolate(recognizer, recording)?;
            self.take(trimmed, recognizer, hint)?;
            return Ok(self.spoke.then(|| Transcript {
                raw: self.pieces.join(" "),
                speech_ms: self.speech_ms,
                heard: std::mem::take(&mut self.heard),
                pieces: 1,
                parts: std::mem::take(&mut self.pieces),
                revised: handed,
            }));
        };
        self.done = recording.len();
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

    /// Where the finished part of `pending` ends, if anywhere: the middle
    /// of the last pause that leaves a long enough piece before it.
    fn find_cut(&mut self, pending: &[f32], recognizer: &mut dyn Recognizer) -> Result<Option<usize>> {
        let Some(loud) = audio::normalize(pending) else { return Ok(None) };
        let Some(found) = recognizer.detect(&loud, audio::DETECTION.threshold) else {
            self.blind = true;
            return Ok(None);
        };
        let regions = found?;
        let Some(last) = regions.last() else { return Ok(None) };
        let cuts = &self.cuts;
        let mut gaps: Vec<Range<usize>> = regions.windows(2).map(|pair| pair[0].end..pair[1].start).collect();
        // Speech followed by enough silence has ended, even if nothing came after it yet.
        if pending.len() >= last.end + cuts.settled {
            gaps.push(last.end..pending.len());
        }
        let middle = |gap: &Range<usize>| gap.start + gap.len() / 2;
        let shortest = cuts.min_piece.max(self.cost_ms as usize * 2 * MS);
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

    fn take(&mut self, trimmed: Trimmed, recognizer: &mut dyn Recognizer, hint: &Hint) -> Result<()> {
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

    /// Recognises a piece on a thread of its own.
    fn launch(&self, mut recognizer: Box<dyn Recognizer + Send>, samples: Vec<f32>, hint: &Hint) -> Job<Answer> {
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

    /// Takes in a piece recognised elsewhere. On an error nothing moves on,
    /// so the piece is tried again.
    fn land(&mut self, cut: usize, speech_ms: u64, answer: Result<Answer>) -> Result<()> {
        let (raw, heard, start, took) = answer?;
        self.record(&raw, heard, speech_ms, start, took);
        self.done += cut;
        Ok(())
    }

    fn record(&mut self, raw: &str, heard: Vec<Heard>, speech_ms: u64, start: Instant, took: Duration) {
        let raw = strip_tags(raw);
        let detail = Detail {
            audio_ms: Some(speech_ms as u32),
            words: trace::words(&raw),
            ..Detail::default()
        };
        self.mark(Stage::Piece, start, took, detail);
        self.cost_ms = took.as_millis() as u64;
        self.spoke = true;
        self.taken += 1;
        self.speech_ms += speech_ms;
        if !raw.is_empty() && !is_phantom(&raw, speech_ms) {
            self.heard.extend(heard);
            self.pieces.push(raw);
        }
    }
}

impl Stream {
    /// Gives up on a stream that has fallen `behind` samples behind the
    /// speaker. The audio being fed is told to stop.
    fn keep_up(&mut self, behind: usize) {
        if self.answered && behind > BEHIND_MS * MS {
            self.broken = true;
            self.feeding = None;
        }
    }
}

/// Gives a stream more audio, and finds how much of it was speech.
fn feed(recognizer: &mut dyn Recognizer, audio: &[f32], stop: &std::sync::atomic::AtomicBool) -> Result<Fed> {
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
fn sentences_end(text: &str, from: usize) -> Option<usize> {
    let tail = text.get(from..)?;
    let bytes = tail.as_bytes();
    (1..bytes.len())
        .rev()
        .find(|&i| matches!(bytes[i - 1], b'.' | b'?' | b'!') && bytes[i].is_ascii_whitespace())
        .map(|i| from + i)
}

#[cfg(test)]
#[path = "../tests/unit/live.rs"]
mod tests;
