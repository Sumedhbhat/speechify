use super::detector::Detector;
use super::devices::{backend, prepare, trusted};
use super::status::{explain, LANGUAGE};
use super::stream::Active;
use crate::asr::{prompt, Heard, Hint};
use crate::Result;
use std::path::Path;
use transcribe_cpp::{Backend, Capabilities, Feature, Model, ModelOptions, Pnc, RunOptions, Session, SessionOptions};

pub struct Engine {
    pub(super) model: Model,
    pub(super) session: Option<Session>,
    pub(super) stream: Option<Active>,
    pub(super) name: String,
    device: String,
    pub(super) capabilities: Capabilities,
    pub(super) detector: Option<Detector>,
    pub(super) heard: Vec<Heard>,
}

impl Engine {
    pub fn open(model: &Path, device: &str) -> Result<Self> {
        Self::open_if(model, device, trusted)
    }

    #[cfg_attr(feature = "fakes", visibility::make(pub))]
    fn open_if(path: &Path, device: &str, usable: fn(&str) -> bool) -> Result<Self> {
        prepare(device)?;
        let engine = Self::load(path, backend(device))?;
        if usable(&engine.device) {
            return Ok(engine);
        }
        drop(engine);
        Self::load(path, Backend::Cpu)
    }

    fn load(path: &Path, backend: Backend) -> Result<Self> {
        let options = ModelOptions {
            backend,
            ..Default::default()
        };
        let model = Model::load_with(path, &options).map_err(explain)?;
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        let session = model
            .session_with(&SessionOptions {
                n_threads: threads as i32,
                ..Default::default()
            })
            .map_err(explain)?;
        let capabilities = model.capabilities().map_err(explain)?;
        let device = model
            .device()
            .ok()
            .map(|info| format!("{} {}", info.kind, info.description))
            .as_deref()
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .unwrap_or("cpu")
            .to_owned();
        Ok(Self {
            model,
            session: Some(session),
            stream: None,
            name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            device,
            capabilities,
            detector: None,
            heard: Vec::new(),
        })
    }

    pub fn supports_vocabulary(&self) -> bool {
        self.model.supports(Feature::Vocabulary)
    }

    pub fn with_detector(mut self, detector: Detector) -> Self {
        self.detector = Some(detector);
        self
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    pub(super) fn options(&self, hint: &Hint) -> Result<RunOptions> {
        Self::run_options(
            &self.capabilities.languages,
            hint.language,
            self.model.supports(Feature::Pnc),
        )
    }

    #[cfg_attr(feature = "fakes", visibility::make(pub))]
    fn run_options(languages: &[String], language: &str, supports_pnc: bool) -> Result<RunOptions> {
        let mut run = RunOptions::default();
        if !language.is_empty() && !languages.is_empty() {
            if !languages.iter().any(|known| known == language) {
                return Err(LANGUAGE.into());
            }
            run.language = Some(language.to_owned());
        }
        if supports_pnc {
            run.pnc = Pnc::On;
        }
        Ok(run)
    }

    pub(super) fn offline_options(&self, hint: &Hint) -> Result<RunOptions> {
        let mut run = self.options(hint)?;
        if self.model.supports(Feature::ContextPrompt) {
            let context = prompt(&Hint {
                vocabulary: &[],
                ..*hint
            });
            run.prompt = (!context.is_empty()).then(|| context.replace('\0', " "));
        }
        if self.supports_vocabulary() {
            run.vocabulary = hint.vocabulary.iter().map(|term| term.replace('\0', " ")).collect();
        }
        Ok(run)
    }

    #[cfg(feature = "fakes")]
    pub fn languages_mut(&mut self) -> &mut Vec<String> {
        &mut self.capabilities.languages
    }
}
