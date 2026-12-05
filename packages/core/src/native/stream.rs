use super::api::{stopped, Api};
use super::engine::Engine;
use super::ffi::StreamText;
use super::status::{check, explain};
use super::strings::read_utf8_lossy;
use crate::asr::Streamed;
use crate::Result;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

impl Engine {
    pub(super) fn abandon(&mut self) {
        if std::mem::take(&mut self.streaming) {
            unsafe { (self.runtime.api.transcribe_stream_reset)(self.session) };
        }
    }

    pub(super) fn step(&mut self, stop: &AtomicBool, run: impl FnOnce(&Api, *mut c_void) -> i32) -> Result<Streamed> {
        if !self.streaming {
            return Err("No speech is being recognised as it comes".into());
        }
        // Work nobody wants any more, such as a cancelled feed that only now
        // got the model, must not touch a stream a newer dictation started.
        if stop.load(Ordering::SeqCst) {
            return Err(explain(13));
        }
        let api = &self.runtime.api;
        let flag = stop as *const AtomicBool as *mut c_void;
        let status = unsafe {
            (api.transcribe_set_abort_callback)(self.session, Some(stopped), flag);
            let status = run(api, self.session);
            (api.transcribe_set_abort_callback)(self.session, None, ptr::null_mut());
            status
        };
        if let Err(error) = check(status) {
            self.abandon();
            return Err(error);
        }
        unsafe {
            let mut out: StreamText = std::mem::zeroed();
            (api.transcribe_stream_text_init)(&mut out);
            check((api.transcribe_stream_get_text)(self.session, &mut out))?;
            Ok(Streamed {
                settled: read_utf8_lossy(out.committed_text, out.committed_text_bytes),
                full: read_utf8_lossy(out.full_text, out.full_text_bytes),
            })
        }
    }
}
