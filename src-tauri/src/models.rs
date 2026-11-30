//! `Engines` for a real desktop: loads and keeps the speech and language models.

use crate::diagnostics;
use speechify_controller::app::Engines;
use speechify_core::llm::{Chat, Rewriter};
use speechify_core::native::{Detector, Engine, DETECTOR_FILE};
use speechify_core::pipeline::speech::{SpeechService, VoiceDetector, VoiceGate};
use speechify_core::pipeline::transcribe::{Recognizer, Remote, Shared};
use speechify_core::pipeline::Services;
use speechify_core::settings::Settings;
use speechify_core::{catalog, Result};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Delegates every recognizer operation without logging audio, hints or text.
struct Diagnosed(Box<dyn Recognizer + Send>);

impl Recognizer for Diagnosed {
    fn name(&self) -> &str {
        self.0.name()
    }
    fn transcribe(&mut self, audio: &[f32], hint: &speechify_core::pipeline::transcribe::Hint) -> Result<String> {
        diagnostics::attempt("speech.transcribe", || self.0.transcribe(audio, hint))
    }
    fn transcribe_until(
        &mut self,
        audio: &[f32],
        hint: &speechify_core::pipeline::transcribe::Hint,
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<String> {
        diagnostics::attempt("speech.transcribe", || self.0.transcribe_until(audio, hint, stop))
    }
    fn heard(&self) -> Vec<speechify_core::pipeline::transcribe::Heard> {
        self.0.heard()
    }
    fn streams(&self) -> bool {
        self.0.streams()
    }
    fn stream_start(
        &mut self,
        hint: &speechify_core::pipeline::transcribe::Hint,
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<()> {
        diagnostics::attempt("speech.stream_start", || self.0.stream_start(hint, stop))
    }
    fn stream_feed(
        &mut self,
        audio: &[f32],
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<speechify_core::pipeline::transcribe::Streamed> {
        diagnostics::attempt("speech.stream_feed", || self.0.stream_feed(audio, stop))
    }
    fn stream_end(
        &mut self,
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<speechify_core::pipeline::transcribe::Streamed> {
        diagnostics::attempt("speech.stream_end", || self.0.stream_end(stop))
    }
}

struct DiagnosedDetector(Detector);

impl VoiceDetector for DiagnosedDetector {
    fn speech(&mut self, audio: &[f32], threshold: f64) -> Result<Vec<std::ops::Range<usize>>> {
        diagnostics::scope("speech.detect", || {
            let result = self.0.speech(audio, threshold);
            diagnostics::event("speech.detect", if result.is_ok() { "ok" } else { "error" });
            result
        })
    }
}

struct DiagnosedChat(Chat);

impl Rewriter for DiagnosedChat {
    fn rewrite(&self, system: &str, user: &str) -> Result<String> {
        diagnostics::attempt("rewrite", || self.0.rewrite(system, user))
    }
    fn rewrite_timed(&self, system: &str, user: &str) -> Result<(String, speechify_core::trace::ModelTime)> {
        diagnostics::attempt("rewrite", || self.0.rewrite_timed(system, user))
    }
    fn model(&self) -> &str {
        self.0.model()
    }
    fn share(&self) -> Option<Box<dyn Rewriter + Send>> {
        Some(Box::new(DiagnosedChat(self.0.clone())))
    }
}

/// What the UI shows about the speech engine.
#[derive(Debug, Clone, Default)]
pub struct SpeechStatus {
    pub ready: bool,
    pub device: String,
    pub error: String,
}

pub struct Models {
    pub runtime_dir: PathBuf,
    pub models_dir: PathBuf,
    pub status: Arc<Mutex<SpeechStatus>>,
    /// The loaded everyday recogniser and the settings it was loaded for.
    /// Pieces of a recording are recognised with it on threads of their own.
    everyday: Option<(String, Shared<Diagnosed>)>,
    speech: Vec<Box<dyn SpeechService + Send>>,
    detector: Option<DiagnosedDetector>,
    hooks_for: Option<(String, bool)>,
    chat: Option<(String, DiagnosedChat)>,
    teacher: Option<Diagnosed>,
    teacher_chat: Option<DiagnosedChat>,
    warmed: Option<Instant>,
}

impl Models {
    pub fn new(runtime_dir: PathBuf, models_dir: PathBuf, status: Arc<Mutex<SpeechStatus>>) -> Models {
        Models {
            runtime_dir,
            models_dir,
            status,
            everyday: None,
            speech: Vec::new(),
            detector: None,
            hooks_for: None,
            chat: None,
            teacher: None,
            teacher_chat: None,
            warmed: None,
        }
    }

    fn open(&self, model: &catalog::Model, device: &str) -> Result<(Diagnosed, String)> {
        if !catalog::installed(&self.models_dir, model) {
            return Err(format!(
                "{} is not downloaded yet. Open Speechify and download it under Models.",
                model.name
            ));
        }
        let engine = diagnostics::attempt("model.open", || {
            Engine::open(&self.runtime_dir, &catalog::path(&self.models_dir, model), device)
        })?;
        let device = engine.device().to_string();
        Ok((Diagnosed(Box::new(engine)), device))
    }

    fn open_detector(&self, device: &str) -> Option<Detector> {
        // The voice detector ships with the runtime. Without it, speech is
        // found by loudness, which can miss very quiet speech.
        let file = self.runtime_dir.join(DETECTOR_FILE);
        diagnostics::attempt("detector.open", || Detector::open(&self.runtime_dir, &file, device)).ok()
    }

    fn load_hooks(&mut self, speech: &speechify_core::settings::Speech) {
        let wanted = (speech.device.clone(), speech.voice_gate);
        if self.hooks_for.as_ref() == Some(&wanted) {
            return;
        }
        self.hooks_for = Some(wanted);
        self.detector = self.open_detector(&speech.device).map(DiagnosedDetector);
        self.speech.clear();
        if speech.voice_gate {
            if let Some(gate) = self.open_detector(&speech.device) {
                self.speech
                    .push(Box::new(VoiceGate::new(Box::new(DiagnosedDetector(gate)))));
            }
        }
    }

    fn load_everyday(&mut self, settings: &Settings) -> Result<()> {
        let speech = &settings.speech;
        let key = format!(
            "{}|{}|{}|{}|{}",
            speech.device, speech.remote_url, speech.remote_model, speech.remote_key, speech.voice_gate
        );
        if self.everyday.as_ref().is_some_and(|(loaded, _)| *loaded == key) {
            return Ok(());
        }
        // Free the old model before loading the new one.
        self.everyday = None;
        self.speech.clear();
        self.detector = None;
        self.hooks_for = None;
        let loaded = if speech.remote_url.trim().is_empty() {
            let opened = self.open(&catalog::dictation(), &speech.device);
            if opened.is_ok() {
                self.load_hooks(speech);
            }
            opened
        } else {
            Ok((
                Diagnosed(Box::new(Remote::new(
                    &speech.remote_url,
                    &speech.remote_key,
                    &speech.remote_model,
                ))),
                format!("server {}", speech.remote_url),
            ))
        };
        let mut status = self.status.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match loaded {
            Ok((recognizer, device)) => {
                *status = SpeechStatus {
                    ready: true,
                    device,
                    error: String::new(),
                };
                self.everyday = Some((key, Shared::new(recognizer)));
                Ok(())
            }
            Err(error) => {
                *status = SpeechStatus {
                    ready: false,
                    device: String::new(),
                    error: error.clone(),
                };
                Err(error)
            }
        }
    }

    /// Loads the everyday model ahead of the first dictation.
    pub fn preload(&mut self, settings: &Settings) {
        let _ = diagnostics::attempt("model.preload", || self.load_everyday(settings));
    }

    /// Frees the teacher's models once a review is over.
    pub fn release_teacher(&mut self) {
        self.teacher = None;
        self.teacher_chat = None;
    }
}

fn chat(settings: &Settings, model: &str, timeout: Duration) -> DiagnosedChat {
    DiagnosedChat(Chat::new(&settings.rewrite.url, &settings.rewrite.key, model, timeout))
}

/// How long dropping the models waits for a piece still being recognised
/// to let go of the model. The exit path waits a little longer than this
/// for the worker, so the process never ends with the model still loaded.
pub const RELEASE_WAIT: Duration = Duration::from_secs(60);

impl Drop for Models {
    /// A piece still being recognised elsewhere holds the model too. The
    /// model must be gone once the worker stops (Metal asserts at exit that
    /// nothing is left on the GPU), so wait for it to let go. The piece was
    /// told to stop, but the runtime cannot stop inside the encoder, so this
    /// can take as long as one piece. The bound only guards against a
    /// runtime that never returns.
    fn drop(&mut self) {
        if let Some((_, recognizer)) = &self.everyday {
            if !recognizer.wait_alone(RELEASE_WAIT) {
                diagnostics::event("model.release", "still in use");
            }
        }
    }
}

impl Engines for Models {
    fn everyday(&mut self, settings: &Settings) -> Result<Services<'_>> {
        self.load_everyday(settings)?;
        let rewrite = &settings.rewrite;
        let key = format!(
            "{}|{}|{}|{}",
            rewrite.url, rewrite.key, rewrite.model, rewrite.timeout_ms
        );
        if !rewrite.enabled {
            self.chat = None;
        } else if self.chat.as_ref().is_none_or(|(built, _)| *built != key) {
            self.chat = Some((
                key,
                chat(
                    settings,
                    &rewrite.model,
                    Duration::from_millis(rewrite.timeout_ms.max(500)),
                ),
            ));
        }
        let recognizer = self
            .everyday
            .as_mut()
            .map(|(_, recognizer)| recognizer as &mut dyn Recognizer)
            .ok_or("The speech model is not loaded")?;
        let local = settings.speech.remote_url.trim().is_empty();
        Ok(Services {
            speech: if local { &mut self.speech } else { &mut [] },
            detector: self
                .detector
                .as_mut()
                .filter(|_| local)
                .map(|detector| detector as &mut dyn VoiceDetector),
            recognizer,
            rewriter: self.chat.as_ref().map(|(_, chat)| chat as &dyn Rewriter),
        })
    }

    fn teacher(&mut self, settings: &Settings) -> Result<Services<'_>> {
        if self.teacher.is_none() {
            // The teacher runs on the same device as live dictation.
            self.teacher = Some(self.open(&catalog::teacher(), &settings.speech.device)?.0);
        }
        self.load_hooks(&settings.speech);
        // The larger language model may take a while per dictation; nobody is waiting.
        let teacher_chat = chat(settings, &settings.teacher.rewrite_model, Duration::from_secs(180));
        let available = settings.rewrite.enabled
            && teacher_chat
                .0
                .models()
                .is_ok_and(|models| models.contains(&settings.teacher.rewrite_model));
        self.teacher_chat = available.then_some(teacher_chat);
        let recognizer = self
            .teacher
            .as_mut()
            .map(|recognizer| recognizer as &mut dyn Recognizer)
            .ok_or("The teacher model is not loaded")?;
        Ok(Services {
            speech: &mut self.speech,
            detector: self
                .detector
                .as_mut()
                .map(|detector| detector as &mut dyn VoiceDetector),
            recognizer,
            rewriter: self.teacher_chat.as_ref().map(|chat| chat as &dyn Rewriter),
        })
    }

    fn warm(&mut self, settings: &Settings) {
        // Ollama unloads idle models; nudge it while the user is still speaking
        // so the cleanup that follows does not wait for a reload.
        let recently = self.warmed.is_some_and(|at| at.elapsed() < Duration::from_secs(240));
        if !settings.rewrite.enabled || recently {
            return;
        }
        self.warmed = Some(Instant::now());
        let warmer = chat(settings, &settings.rewrite.model, Duration::from_secs(60));
        std::thread::spawn(move || {
            let _ = diagnostics::attempt("rewrite.warm", || warmer.0.warm());
        });
    }
}
