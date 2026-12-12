use speechify_core::asr::Recognizer;
use speechify_core::llm::Rewriter;
use speechify_core::settings::Settings;
use speechify_core::Result;

pub trait Engines {
    fn everyday(&mut self, settings: &Settings) -> Result<(&mut dyn Recognizer, Option<&dyn Rewriter>)>;
    fn teacher(&mut self, settings: &Settings) -> Result<(&mut dyn Recognizer, Option<&dyn Rewriter>)>;
    fn warm(&mut self, settings: &Settings);
}
