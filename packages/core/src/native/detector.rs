use super::ffi::{LoadParams, VadParams, VadResult, VadSegment, VadSessionParams, ROLE_VAD};
use super::runtime::{runtime, Runtime, MASK_ALL, MASK_CPU, RUNTIME};
use super::status::check;
use super::strings::c_string;
use crate::Result;
use std::ffi::c_void;
use std::ops::Range;
use std::path::Path;
use std::ptr;

pub const DETECTOR_FILE: &str = "silero-vad-v6.2-F32.gguf";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detection {
    pub threshold: f64,
    pub min_speech_ms: i32,
    pub min_silence_ms: i32,
}

pub struct Detector {
    pub(super) runtime: &'static Runtime,
    pub(super) model: *mut c_void,
    pub(super) session: *mut c_void,
}

// Owned by one worker thread at a time, like `Engine`.
unsafe impl Send for Detector {}

impl Detector {
    /// Loads the detector model. It always runs on the CPU (it is tiny), but
    /// `device` fixes which backends the process may use, as for `Engine`.
    pub fn open(runtime_dir: &Path, model: &Path, device: &str) -> Result<Detector> {
        let runtime = runtime(&RUNTIME, runtime_dir, if device == "cpu" { MASK_CPU } else { MASK_ALL })?;
        let api = &runtime.api;
        unsafe {
            let mut params: LoadParams = std::mem::zeroed();
            (api.transcribe_model_load_params_init)(&mut params);
            params.backend = 1;
            let path = c_string(&model.to_string_lossy());
            let mut handle = ptr::null_mut();
            check((api.transcribe_model_load_file)(path.as_ptr(), &params, &mut handle))?;
            let mut detector = Detector {
                runtime,
                model: handle,
                session: ptr::null_mut(),
            };
            if (api.transcribe_model_roles)(handle) & ROLE_VAD == 0 {
                return Err("That file is not a voice-detection model".into());
            }
            let mut session: VadSessionParams = std::mem::zeroed();
            (api.transcribe_vad_session_params_init)(&mut session);
            session.n_threads = 1;
            check((api.transcribe_vad_session_init)(
                handle,
                &session,
                &mut detector.session,
            ))?;
            Ok(detector)
        }
    }

    pub fn speech(&mut self, audio: &[f32], how: &Detection) -> Result<Vec<Range<usize>>> {
        let api = &self.runtime.api;
        unsafe {
            let mut params: VadParams = std::mem::zeroed();
            (api.transcribe_vad_params_init)(&mut params);
            params.threshold = how.threshold;
            params.min_speech_ms = how.min_speech_ms;
            params.min_silence_ms = how.min_silence_ms;
            // The runtime rejects empty input; empty audio simply has no speech.
            let samples = audio.len().max(1);
            let padded = [0.0f32];
            let pcm = if audio.is_empty() { padded.as_ptr() } else { audio.as_ptr() };
            check((api.transcribe_vad_run)(self.session, pcm, samples as i32, &params))?;
            let mut result: VadResult = std::mem::zeroed();
            (api.transcribe_vad_result_init)(&mut result);
            check((api.transcribe_vad_get_result)(self.session, &mut result))?;
            let mut regions = Vec::with_capacity(result.n_segments.max(0) as usize);
            for index in 0..result.n_segments {
                let mut segment: VadSegment = std::mem::zeroed();
                (api.transcribe_vad_segment_init)(&mut segment);
                check((api.transcribe_vad_get_segment)(self.session, index, &mut segment))?;
                regions.push(segment.start_sample as usize..segment.end_sample.min(audio.len() as i64) as usize);
            }
            Ok(regions)
        }
    }
}

impl Drop for Detector {
    fn drop(&mut self) {
        unsafe {
            (self.runtime.api.transcribe_vad_session_free)(self.session);
            (self.runtime.api.transcribe_model_free)(self.model);
        }
    }
}
