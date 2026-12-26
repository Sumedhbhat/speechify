use crate::platform::Released;
use crate::recognizer::Dictation;
use crate::{Recognizer, Result, SAMPLE_RATE, Transcript, insight};
use std::time::{Duration, Instant};
use tracing::Span;

const SECOND: usize = SAMPLE_RATE as usize;
const BEHIND: usize = 4 * SECOND;
const SEGMENT: usize = 90 * SECOND;
const PIECE: usize = 10 * SECOND;
const HOLD: usize = 2 * SECOND;
const SEARCH: usize = 4 * SECOND;
const PAUSE: f32 = 0.05;
const SHORTEST_PIECE: usize = SECOND / 10;
const FRAME: usize = SECOND / 100;
const SMOOTHING: usize = 10;
const KEEPING_UP: u32 = 10;
const SILENT: f32 = 1.0 / 256.0;

pub trait Ear {
    fn hear(&mut self) -> Result<(Vec<f32>, Option<Released>)>;
    fn heard(&mut self, live: Transcript);
}

pub fn transcribe(recognizer: &mut Recognizer, ear: &mut impl Ear) -> Result<Option<(String, Span)>> {
    let mut work = Work::default();
    let mut streaming = true;
    loop {
        let ended = if streaming { work.stream(recognizer, ear)? } else { work.catch_up(recognizer, ear)? };
        match ended {
            Segment::Rotated | Segment::KeptUp => streaming = true,
            Segment::Behind => {
                tracing::info!("the speech model fell behind; catching up in pieces");
                streaming = false;
            }
            Segment::Ended(None) => return Ok(None),
            Segment::Ended(Some(released)) => return Ok(Some((work.said, released))),
        }
    }
}

pub fn transcribe_recording(recognizer: &mut Recognizer, audio: Vec<f32>) -> Result<String> {
    let mut work = Work {
        pending: audio,
        ..Work::default()
    };
    work.transcribe_rest(recognizer)?;
    Ok(work.said)
}

enum Segment {
    Rotated,
    Behind,
    KeptUp,
    Ended(Option<Span>),
}

#[derive(Default)]
struct Work {
    said: String,
    pending: Vec<f32>,
}

impl Work {
    fn stream(&mut self, recognizer: &mut Recognizer, ear: &mut impl Ear) -> Result<Segment> {
        let mut dictation = recognizer.dictation()?;
        let mut fed = 0;
        loop {
            if fed >= SEGMENT && self.pending.len() >= HOLD {
                let held = &self.pending[..self.pending.len().min(BEHIND)];
                let cut = pause(held).or_else(|| (self.pending.len() >= BEHIND).then(|| quietest(held)));
                if let Some(cut) = cut {
                    self.finish_at(dictation, cut)?;
                    return Ok(Segment::Rotated);
                }
            }
            if self.pending.len() > BEHIND {
                self.finish_at_pause(dictation)?;
                return Ok(Segment::Behind);
            }
            if fed < SEGMENT && !self.pending.is_empty() {
                fed += self.pending.len();
                let live = dictation.feed(&self.pending)?;
                self.pending.clear();
                if let Some(live) = live {
                    ear.heard(self.with(live));
                }
            }
            let (samples, released) = ear.hear()?;
            self.pending.extend(samples);
            if let Some(released) = released {
                let Some(released) = spoken(released) else {
                    return Ok(Segment::Ended(None));
                };
                {
                    let _released = released.enter();
                    let _timed = insight::finish_span().entered();
                    if self.finish_stream(dictation)? {
                        self.transcribe_rest(recognizer)?;
                    }
                }
                return Ok(Segment::Ended(Some(released)));
            }
        }
    }

    fn catch_up(&mut self, recognizer: &mut Recognizer, ear: &mut impl Ear) -> Result<Segment> {
        let mut fast = false;
        loop {
            while self.pending.len() >= PIECE {
                let cut = self.piece_end();
                let took = self.transcribe_piece(recognizer, cut)?;
                ear.heard(self.with(Transcript::default()));
                fast = took * KEEPING_UP < seconds(cut);
            }
            let (samples, released) = ear.hear()?;
            self.pending.extend(samples);
            if std::mem::take(&mut fast) && released.is_none() && self.pending.len() < BEHIND {
                return Ok(Segment::KeptUp);
            }
            if let Some(released) = released {
                let Some(released) = spoken(released) else {
                    return Ok(Segment::Ended(None));
                };
                {
                    let _released = released.enter();
                    let _timed = insight::finish_span().entered();
                    self.transcribe_rest(recognizer)?;
                }
                return Ok(Segment::Ended(Some(released)));
            }
        }
    }

    fn finish_stream(&mut self, mut dictation: Dictation<'_>) -> Result<bool> {
        if self.pending.len() > BEHIND {
            self.finish_at_pause(dictation)?;
            return Ok(true);
        }
        dictation.feed(&self.pending)?;
        self.pending.clear();
        let text = dictation.finish()?;
        self.add(&text);
        Ok(false)
    }

    fn piece_end(&self) -> usize {
        PIECE - SEARCH + quietest(&self.pending[PIECE - SEARCH..PIECE])
    }

    fn finish_at_pause(&mut self, dictation: Dictation<'_>) -> Result<()> {
        let cut = quietest(&self.pending[..SEARCH.min(self.pending.len())]);
        self.finish_at(dictation, cut)
    }

    fn finish_at(&mut self, mut dictation: Dictation<'_>, cut: usize) -> Result<()> {
        dictation.feed(&self.pending[..cut])?;
        self.pending.drain(..cut);
        let text = dictation.finish()?;
        self.add(&text);
        Ok(())
    }

    fn transcribe_rest(&mut self, recognizer: &mut Recognizer) -> Result<()> {
        while !self.pending.is_empty() {
            let cut = if self.pending.len() <= PIECE + HOLD { self.pending.len() } else { self.piece_end() };
            self.transcribe_piece(recognizer, cut)?;
        }
        Ok(())
    }

    fn transcribe_piece(&mut self, recognizer: &mut Recognizer, cut: usize) -> Result<Duration> {
        let began = Instant::now();
        let piece = &self.pending[..cut];
        if piece.len() >= SHORTEST_PIECE && !is_silent(piece) {
            let text = recognizer.transcribe(piece)?;
            self.add(&text);
        }
        self.pending.drain(..cut);
        Ok(began.elapsed())
    }

    fn add(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if !self.said.is_empty() {
            self.said.push(' ');
        }
        self.said.push_str(text);
    }

    fn with(&self, live: Transcript) -> Transcript {
        let committed = match (self.said.is_empty(), live.committed.trim().is_empty()) {
            (true, _) => live.committed,
            (false, true) => self.said.clone(),
            (false, false) => format!("{} {}", self.said, live.committed.trim_start()),
        };
        Transcript {
            committed,
            tentative: live.tentative,
        }
    }
}

fn spoken(released: Released) -> Option<Span> {
    match released {
        Released::Spoken(released) => Some(released),
        Released::TooSoon => None,
    }
}

fn seconds(samples: usize) -> Duration {
    Duration::from_secs_f64(samples as f64 / f64::from(SAMPLE_RATE))
}

fn is_silent(audio: &[f32]) -> bool {
    audio.iter().all(|sample| sample.abs() < SILENT)
}

fn pause(audio: &[f32]) -> Option<usize> {
    let (windows, quietest) = windows(audio)?;
    let mean = windows.iter().sum::<f32>() / windows.len() as f32;
    (windows[quietest] <= mean * PAUSE).then_some((quietest + SMOOTHING / 2) * FRAME)
}

fn quietest(audio: &[f32]) -> usize {
    windows(audio).map_or(audio.len(), |(_, quietest)| (quietest + SMOOTHING / 2) * FRAME)
}

fn windows(audio: &[f32]) -> Option<(Vec<f32>, usize)> {
    let energy: Vec<f32> = audio
        .as_chunks::<FRAME>()
        .0
        .iter()
        .map(|frame| frame.iter().map(|sample| sample * sample).sum())
        .collect();
    let windows: Vec<f32> = energy.windows(SMOOTHING).map(|window| window.iter().sum()).collect();
    let quietest = windows
        .iter()
        .enumerate()
        .min_by(|(_, one), (_, other)| one.total_cmp(other))?
        .0;
    Some((windows, quietest))
}
