use super::context::TextContext;
use crate::services::Services;
use std::sync::OnceLock;

pub trait TextStep {
    fn apply(&self, text: String, context: &mut TextContext) -> String;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Piece,
    Whole,
}

pub type Build = for<'a> fn(&Services<'a>) -> Box<dyn TextStep + 'a>;

pub struct TextStepFactory {
    pub name: &'static str,
    pub priority: u16,
    pub scope: Scope,
    pub build: Build,
}

pub struct DictationStep(pub TextStepFactory);

inventory::collect!(DictationStep);

pub fn dictation_steps() -> &'static [&'static TextStepFactory] {
    static STEPS: OnceLock<Vec<&'static TextStepFactory>> = OnceLock::new();
    STEPS.get_or_init(|| sorted(inventory::iter::<DictationStep>.into_iter().map(|step| &step.0)))
}

pub fn sorted(factories: impl Iterator<Item = &'static TextStepFactory>) -> Vec<&'static TextStepFactory> {
    let mut factories: Vec<_> = factories.collect();
    factories.sort_by_key(|factory| (factory.priority, factory.name));
    factories
}
