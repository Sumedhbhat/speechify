use speechify_core::Result;

pub trait Clipboard {
    fn copy(&mut self, text: &str) -> Result<()>;
}
