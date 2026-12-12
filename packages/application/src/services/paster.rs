use speechify_core::context::PasteKeys;
use speechify_core::Result;

pub trait Paster {
    fn paste(&mut self, text: &str, keys: PasteKeys, restore_ms: u64) -> Result<()>;
    fn press_enter(&mut self);
}
