use super::Desktop;
use crate::diagnostics;
use speechify_application::services::Microphone;
use speechify_core::audio;
use speechify_core::Result;
use speechify_os::capture::Recorder;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::Emitter;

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
