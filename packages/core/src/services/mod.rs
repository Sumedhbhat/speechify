mod circuit;
mod language_model;
mod vocabulary;

pub use circuit::RewriteCircuit;
pub use language_model::{LanguageModel, SharedModel};
pub use vocabulary::Vocabulary;

use crate::settings::Settings;
use std::sync::Arc;

pub struct Services<'a> {
    pub settings: Arc<Settings>,
    pub vocabulary: Arc<Vocabulary>,
    pub language_model: Option<LanguageModel<'a>>,
}

impl Services<'_> {
    pub fn shared(&self) -> Option<SharedServices> {
        let language_model = match &self.language_model {
            Some(model) => Some(model.shared()?),
            None => None,
        };
        Some(SharedServices {
            settings: Arc::clone(&self.settings),
            vocabulary: Arc::clone(&self.vocabulary),
            language_model,
        })
    }
}

pub struct SharedServices {
    pub settings: Arc<Settings>,
    pub vocabulary: Arc<Vocabulary>,
    pub language_model: Option<SharedModel>,
}

impl SharedServices {
    pub fn reach(&self) -> Services<'static> {
        Services {
            settings: Arc::clone(&self.settings),
            vocabulary: Arc::clone(&self.vocabulary),
            language_model: self.language_model.as_ref().map(SharedModel::reach),
        }
    }
}
