use super::api::stopped;
use super::engine::Engine;
use super::ffi::{RunParams, StreamParams, FEATURE_CONTEXT_PROMPT, FEATURE_PNC, FEATURE_VOCABULARY, PNC_ON};
use super::status::{check, explain};
use super::strings::c_string;
use crate::asr::{prompt, Hint, Recognizer, Streamed, NOT_STREAMING};
use crate::Result;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ops::Range;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

impl Recognizer for Engine {
    fn transcribe(&mut self, audio: &[f32], hint: &Hint) -> Result<String> {
        self.transcribe_until(audio, hint, &AtomicBool::new(false))
    }

    fn transcribe_until(&mut self, audio: &[f32], hint: &Hint, stop: &AtomicBool) -> Result<String> {
        if !self.knows(hint.language) {
            return Err(explain(10));
        }
        self.abandon();
        let api = &self.runtime.api;
        let supports = |feature| unsafe { (api.transcribe_model_supports)(self.model, feature) };
        let language = c_string(hint.language);
        let context = c_string(&prompt(&Hint {
            vocabulary: &[],
            ..*hint
        }));
        let terms: Vec<CString> = hint.vocabulary.iter().map(|term| c_string(term)).collect();
        let pointers: Vec<*const c_char> = terms.iter().map(|term| term.as_ptr()).collect();
        let mut pieces = Vec::new();
        self.heard.clear();
        // The runtime checks the flag between decoding steps; the callback
        // is cleared again before `stop` can go away.
        let flag = stop as *const AtomicBool as *mut c_void;
        unsafe { (api.transcribe_set_abort_callback)(self.session, Some(stopped), flag) };
        let mut finished = Ok(());
        for chunk in audio.chunks(self.max_samples.max(16_000)) {
            unsafe {
                let mut params: RunParams = std::mem::zeroed();
                (api.transcribe_run_params_init)(&mut params);
                if self.languages.iter().any(|known| known == hint.language) {
                    params.language = language.as_ptr();
                }
                params.pnc = if supports(FEATURE_PNC) { PNC_ON } else { params.pnc };
                if supports(FEATURE_CONTEXT_PROMPT) && !context.as_bytes().is_empty() {
                    params.prompt = context.as_ptr();
                }
                if supports(FEATURE_VOCABULARY) && !pointers.is_empty() {
                    params.vocabulary = pointers.as_ptr();
                    params.n_vocabulary = pointers.len() as i32;
                }
                finished = check((api.transcribe_run)(
                    self.session,
                    chunk.as_ptr(),
                    chunk.len() as i32,
                    &params,
                ));
                if finished.is_err() {
                    break;
                }
                let text = (api.transcribe_full_text)(self.session);
                if !text.is_null() {
                    pieces.push(CStr::from_ptr(text).to_string_lossy().trim().to_string());
                }
                let words = self.words();
                self.heard.extend(words);
            }
        }
        unsafe { (api.transcribe_set_abort_callback)(self.session, None, ptr::null_mut()) };
        finished?;
        Ok(pieces.join(" ").trim().to_string())
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn heard(&self) -> Vec<crate::asr::Heard> {
        self.heard.clone()
    }

    fn streams(&self) -> bool {
        self.streams
    }

    fn stream_start(&mut self, hint: &Hint, stop: &AtomicBool) -> Result<()> {
        if !self.streams {
            return Err(NOT_STREAMING.into());
        }
        if !self.knows(hint.language) {
            return Err(explain(10));
        }
        if stop.load(Ordering::SeqCst) {
            return Err(explain(13));
        }
        let api = &self.runtime.api;
        unsafe { (api.transcribe_stream_reset)(self.session) };
        self.streaming = false;
        self.heard.clear();
        let language = c_string(hint.language);
        unsafe {
            let mut run: RunParams = std::mem::zeroed();
            (api.transcribe_run_params_init)(&mut run);
            let known = self.languages.iter().any(|known| known == hint.language);
            run.language = if known { language.as_ptr() } else { run.language };
            let pnc = (api.transcribe_model_supports)(self.model, FEATURE_PNC);
            run.pnc = if pnc { PNC_ON } else { run.pnc };
            let mut stream: StreamParams = std::mem::zeroed();
            (api.transcribe_stream_params_init)(&mut stream);
            check((api.transcribe_stream_begin)(self.session, &run, &stream))?;
        }
        self.streaming = true;
        Ok(())
    }

    fn stream_feed(&mut self, audio: &[f32], stop: &AtomicBool) -> Result<Streamed> {
        // The runtime refuses an empty feed; nothing new leaves the text as it was.
        self.step(stop, |api, session| unsafe {
            if audio.is_empty() {
                0
            } else {
                (api.transcribe_stream_feed)(session, audio.as_ptr(), audio.len() as i32, ptr::null_mut())
            }
        })
    }

    fn stream_end(&mut self, stop: &AtomicBool) -> Result<Streamed> {
        let ended = self.step(stop, |api, session| unsafe {
            (api.transcribe_stream_finalize)(session, ptr::null_mut())
        })?;
        self.streaming = false;
        self.heard = unsafe { self.words() };
        // A stream that reached the model's limit still ends "fine"; this is
        // the only sign that its text is cut short.
        let truncated = unsafe { (self.runtime.api.transcribe_was_truncated)(self.session) };
        check(if truncated { 17 } else { 0 })?;
        Ok(ended)
    }

    fn detect(&mut self, audio: &[f32], threshold: f64) -> Option<Result<Vec<Range<usize>>>> {
        let detector = self.detector.as_mut()?;
        Some(detector.speech(
            audio,
            &crate::native::Detection {
                threshold,
                ..crate::audio::DETECTION
            },
        ))
    }
}
