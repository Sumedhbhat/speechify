mod circuit;
mod vocabulary;

pub use circuit::RewriteCircuit;
pub use vocabulary::Vocabulary;

use crate::llm::Rewriter;
use crate::settings::Settings;
use std::sync::Arc;

pub struct Services<'a> {
    pub settings: Arc<Settings>,
    pub vocabulary: Arc<Vocabulary>,
    pub rewriter: Option<&'a dyn Rewriter>,
    pub cooling: bool,
}
