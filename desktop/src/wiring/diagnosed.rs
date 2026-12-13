use crate::diagnostics;
use speechify_core::asr::Recognizer;
use speechify_core::llm::{Chat, Rewriter};
use speechify_core::Result;

pub(super) struct Diagnosed(pub(super) Box<dyn Recognizer + Send>);

impl Recognizer for Diagnosed {
    fn name(&self) -> &str {
        self.0.name()
    }
    fn transcribe(&mut self, audio: &[f32], hint: &speechify_core::asr::Hint) -> Result<String> {
        diagnostics::trace_result("speech.transcribe", || self.0.transcribe(audio, hint))
    }
    fn transcribe_until(
        &mut self,
        audio: &[f32],
        hint: &speechify_core::asr::Hint,
        stop: &speechify_core::asr::CancelToken,
    ) -> Result<String> {
        diagnostics::trace_result("speech.transcribe", || self.0.transcribe_until(audio, hint, stop))
    }
    fn detect(&mut self, audio: &[f32], threshold: f64) -> Option<Result<Vec<std::ops::Range<usize>>>> {
        diagnostics::trace_duration("speech.detect", || {
            let result = self.0.detect(audio, threshold);
            diagnostics::event(
                "speech.detect",
                match &result {
                    Some(Ok(_)) => "ok",
                    Some(Err(_)) => "error",
                    None => "unavailable",
                },
            );
            result
        })
    }
    fn heard(&self) -> Vec<speechify_core::asr::Heard> {
        self.0.heard()
    }
    fn streams(&self) -> bool {
        self.0.streams()
    }
    fn stream_start(
        &mut self,
        hint: &speechify_core::asr::Hint,
        stop: &speechify_core::asr::CancelToken,
    ) -> Result<()> {
        diagnostics::trace_result("speech.stream_start", || self.0.stream_start(hint, stop))
    }
    fn stream_feed(
        &mut self,
        audio: &[f32],
        stop: &speechify_core::asr::CancelToken,
    ) -> Result<speechify_core::asr::Streamed> {
        diagnostics::trace_result("speech.stream_feed", || self.0.stream_feed(audio, stop))
    }
    fn stream_end(&mut self, stop: &speechify_core::asr::CancelToken) -> Result<speechify_core::asr::Streamed> {
        diagnostics::trace_result("speech.stream_end", || self.0.stream_end(stop))
    }
}

pub(super) struct DiagnosedChat(pub(super) Chat);

impl Rewriter for DiagnosedChat {
    fn rewrite(&self, system: &str, user: &str) -> Result<String> {
        diagnostics::trace_result("rewrite", || self.0.rewrite(system, user))
    }
    fn rewrite_timed(&self, system: &str, user: &str) -> Result<(String, speechify_core::trace::ModelTime)> {
        diagnostics::trace_result("rewrite", || self.0.rewrite_timed(system, user))
    }
    fn model(&self) -> &str {
        self.0.model()
    }
    fn share(&self) -> Option<Box<dyn Rewriter + Send>> {
        Some(Box::new(DiagnosedChat(self.0.clone())))
    }
}
