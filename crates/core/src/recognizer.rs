use crate::{Result, SAMPLE_RATE, Transcript};
use std::path::Path;
use std::sync::Once;
use transcribe_cpp::{Backend, BackendMask, Model, ModelOptions, RunOptions, Session, Stream, StreamOptions};

const FEED_SAMPLES: usize = SAMPLE_RATE as usize / 10;

static BACKENDS: Once = Once::new();

pub struct Recognizer {
    session: Session,
    name: String,
}

impl Recognizer {
    pub fn load(path: impl AsRef<Path>) -> Result<Recognizer> {
        let path = path.as_ref();
        BACKENDS.call_once(allow_usable_backends);
        let model = Model::load(path).or_else(|error| {
            tracing::warn!(%error, "the GPU could not load the speech model, so it runs on the CPU");
            let cpu = ModelOptions {
                backend: Backend::Cpu,
                ..ModelOptions::default()
            };
            Model::load_with(path, &cpu)
        })?;
        let device = model.device().map(|device| device.description).unwrap_or_default();
        tracing::info!(backend = %model.backend(), %device, "the speech model is loaded");
        Ok(Recognizer {
            session: model.session()?,
            name: path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn dictation(&mut self) -> Result<Dictation<'_>> {
        let stream = self.session.stream(&RunOptions::default(), &StreamOptions::default())?;
        Ok(Dictation {
            stream,
            pending: Vec::new(),
        })
    }

    pub fn transcribe(&mut self, audio: &[f32]) -> Result<String> {
        let transcript = self.session.run(audio, &RunOptions::default())?;
        Ok(transcript.text.trim().to_string())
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

fn allow_usable_backends() {
    if !vulkan_is_installed() {
        let cpu = BackendMask::for_backend(Backend::Cpu);
        if let Err(error) = transcribe_cpp::init_backends_with(None::<&Path>, cpu) {
            tracing::warn!(%error, "the GPU could not be ruled out");
        }
    }
}

#[cfg(windows)]
fn vulkan_is_installed() -> bool {
    std::env::var_os("SystemRoot").is_some_and(|root| Path::new(&root).join("System32").join("vulkan-1.dll").is_file())
}

#[cfg(not(windows))]
fn vulkan_is_installed() -> bool {
    true
}
