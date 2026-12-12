use super::Desktop;
use crate::diagnostics;
use speechify_application::services::Paster;
use speechify_core::context::PasteKeys;
use speechify_core::Result;
use speechify_os::typing;
use std::sync::atomic::Ordering;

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
