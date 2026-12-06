use super::Desktop;
use crate::diagnostics;
use speechify_application::services::Clipboard;
use speechify_core::Result;
use speechify_os::typing;

impl Clipboard for Desktop {
    fn copy(&mut self, text: &str) -> Result<()> {
        diagnostics::trace_result("typing.copy", || typing::copy(text))
    }
}
