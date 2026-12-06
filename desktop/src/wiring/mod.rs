use speechify_application::dictation::Controller;
use speechify_core::audio;
use speechify_core::store::Clock;
use speechify_os::capture::Recorder;
use speechify_os::sound;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;
use tauri::AppHandle;

mod audio_files;
mod clipboard;
mod diagnosed;
mod engines;
mod focused_app;
mod microphone;
mod overlay;
mod paster;
mod sounds;
mod startup;
mod time;

pub use engines::{Models, SpeechStatus, RELEASE_WAIT};
pub use startup::{answer_probe, controller, library, runtime_dir};

pub type DictationController = Controller<Desktop, Models>;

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
