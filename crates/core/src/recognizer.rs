use crate::{Result, SAMPLE_RATE, Transcript};
use std::path::Path;
use transcribe_cpp::{Model, RunOptions, Session, Stream, StreamOptions};

const FEED_SAMPLES: usize = SAMPLE_RATE as usize / 10;

pub struct Recognizer {
    session: Session,
}

impl Recognizer {
    pub fn load(path: impl AsRef<Path>) -> Result<Recognizer> {
        let path = path.as_ref();
        let model = Model::load(path)?;
        if !model.capabilities()?.supports_streaming {
            let message = format!(
                "{} cannot stream; use a streaming model such as Parakeet Unified",
                path.display()
            );
            return Err(message.into());
        }
        Ok(Recognizer {
            session: model.session()?,
        })
    }

    pub fn dictation(&mut self) -> Result<Dictation<'_>> {
        let stream = self.session.stream(&RunOptions::default(), &StreamOptions::default())?;
        Ok(Dictation {
            stream,
            pending: Vec::new(),
        })
    }
}

pub struct Dictation<'a> {
    stream: Stream<'a>,
    pending: Vec<f32>,
}

impl Dictation<'_> {
    pub fn feed(&mut self, audio: &[f32]) -> Result<Option<Transcript>> {
        self.pending.extend_from_slice(audio);
        if self.pending.len() < FEED_SAMPLES {
            return Ok(None);
        }
        self.stream.feed(&self.pending)?;
        self.pending.clear();
        let text = self.stream.text();
        Ok(Some(Transcript {
            committed: text.committed,
            tentative: text.tentative,
        }))
    }

    pub fn finish(mut self) -> Result<String> {
        if !self.pending.is_empty() {
            self.stream.feed(&self.pending)?;
        }
        self.stream.finalize()?;
        Ok(self.stream.text().full.trim().to_string())
    }
}
