use crate::{diagnostics, shell};
use speechify_application::services::{AudioFiles, Bar, Clipboard, Focus, FocusedApp, Microphone};
use speechify_application::services::{Overlay, Paster, Sounds, Time};
use speechify_core::audio::{self, Chime};
use speechify_core::context::{PasteKeys, Target};
use speechify_core::store::Clock;
use speechify_core::Result;
use speechify_os::capture::Recorder;
use speechify_os::{capture, focus, sound, typing};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub struct Desktop {
    pub app: AppHandle,
    pub audio_dir: PathBuf,
    recorder: Option<Recorder>,
    converted: Vec<f32>,
    resampler: audio::Resampler,
    started: Instant,
    muted: bool,
    quitting: Arc<AtomicBool>,
}

pub fn clock() -> Clock {
    let now = chrono::Local::now();
    Clock {
        now: now.timestamp(),
        offset_min: now.offset().local_minus_utc() / 60,
    }
}

impl Desktop {
    pub fn new(app: AppHandle, audio_dir: PathBuf, quitting: Arc<AtomicBool>) -> Desktop {
        Desktop {
            app,
            audio_dir,
            recorder: None,
            converted: Vec::new(),
            resampler: audio::Resampler::new(audio::RATE),
            started: Instant::now(),
            muted: false,
            quitting,
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // Also runs when the worker unwinds: close the microphone and restore
        // output before reporting the failed worker to the UI.
        self.recorder.take();
        if self.muted {
            sound::mute(false);
        }
    }
}

impl Microphone for Desktop {
    fn start_capture(&mut self, microphone: &str) -> Result<()> {
        if self.quitting.load(Ordering::SeqCst) {
            return Err("Speechify is quitting.".into());
        }
        let app = self.app.clone();
        let mut last = Instant::now();
        let on_chunk = Box::new(move |chunk: &[f32]| {
            if last.elapsed() >= Duration::from_millis(45) {
                last = Instant::now();
                let _ = app.emit_to("bar", "level", audio::level(chunk));
            }
        });
        let recorder = diagnostics::trace_result("capture.start", || Recorder::start(microphone, on_chunk))?;
        self.converted = Vec::new();
        self.resampler = audio::Resampler::new(recorder.rate());
        self.recorder = Some(recorder);
        Ok(())
    }

    fn stop_capture(&mut self) -> Vec<f32> {
        if let Some((rest, _)) =
            diagnostics::trace_duration("capture.stop", || self.recorder.take().map(Recorder::stop))
        {
            let tail = self.resampler.push(&rest);
            self.converted.extend(tail);
            self.converted.extend(self.resampler.finish());
        }
        std::mem::take(&mut self.converted)
    }

    fn recorded(&mut self, from: usize) -> Vec<f32> {
        if let Some(recorder) = &self.recorder {
            let fresh = self.resampler.push(&recorder.take());
            self.converted.extend(fresh);
        }
        self.converted.get(from..).unwrap_or_default().to_vec()
    }
}

impl FocusedApp for Desktop {
    fn target(&mut self) -> Target {
        diagnostics::trace_duration("focus.target", focus::active_window)
            .map(|window| Target {
                app: window.app,
                process: window.process,
                title: window.title,
            })
            .unwrap_or_default()
    }

    fn focus(&mut self) -> Focus {
        match diagnostics::trace_duration("focus.editable", focus::editable) {
            focus::Editable::Yes => Focus::Editable,
            focus::Editable::No => Focus::NotEditable,
            focus::Editable::Unknown => Focus::Unknown,
        }
    }

    fn selection(&mut self) -> String {
        diagnostics::trace_duration("typing.selection", typing::selection)
    }
}

impl Paster for Desktop {
    fn paste(&mut self, text: &str, keys: PasteKeys, restore_ms: u64) -> Result<()> {
        if self.quitting.load(Ordering::SeqCst) {
            return Err("Speechify is quitting.".into());
        }
        let keys = match keys {
            PasteKeys::Standard => typing::PasteKeys::Standard,
            PasteKeys::WithShift => typing::PasteKeys::WithShift,
            PasteKeys::ShiftInsert => typing::PasteKeys::ShiftInsert,
        };
        diagnostics::trace_result("typing.paste", || typing::paste(text, keys, restore_ms))
    }

    fn press_enter(&mut self) {
        if !self.quitting.load(Ordering::SeqCst) {
            diagnostics::trace_duration("typing.enter", typing::press_enter);
        }
    }
}

impl Clipboard for Desktop {
    fn copy(&mut self, text: &str) -> Result<()> {
        diagnostics::trace_result("typing.copy", || typing::copy(text))
    }
}

impl Sounds for Desktop {
    fn chime(&mut self, chime: Chime) {
        capture::play(move |rate| audio::chime(chime, rate));
    }

    fn mute(&mut self, on: bool) {
        sound::mute(on);
        self.muted = on;
    }
}

impl Overlay for Desktop {
    fn show(&mut self, bar: Bar) {
        diagnostics::event(
            "bar",
            match &bar {
                Bar::Idle => "idle",
                Bar::Listening { .. } => "listening",
                Bar::Processing => "processing",
                Bar::Done { .. } => "done",
                Bar::Card { .. } => "copy_card",
                Bar::Notice { error: true, .. } => "error_notice",
                Bar::Notice { .. } => "notice",
            },
        );
        shell::show_bar(&self.app, &bar);
        if matches!(bar, Bar::Done { .. } | Bar::Card { .. }) {
            let _ = self.app.emit("history-changed", ());
        }
    }
}

impl AudioFiles for Desktop {
    fn save_audio(&mut self, name: &str, samples: &[f32]) -> Result<()> {
        std::fs::create_dir_all(&self.audio_dir).map_err(|e| format!("Could not save the recording: {e}"))?;
        std::fs::write(self.audio_dir.join(name), audio::encode_wav(samples))
            .map_err(|e| format!("Could not save the recording: {e}"))
    }

    fn load_audio(&self, name: &str) -> Result<Vec<f32>> {
        let bytes =
            std::fs::read(self.audio_dir.join(name)).map_err(|e| format!("Could not read the recording: {e}"))?;
        audio::decode_wav(&bytes)
    }

    fn delete_audio(&mut self, name: &str) {
        let _ = std::fs::remove_file(self.audio_dir.join(name));
    }
}

impl Time for Desktop {
    fn clock(&self) -> Clock {
        clock()
    }

    fn monotonic_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
}
