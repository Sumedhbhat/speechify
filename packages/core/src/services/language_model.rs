use crate::llm::Rewriter;
use crate::trace::ModelTime;
use crate::Result;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
enum Reach<'a> {
    Borrowed(&'a dyn Rewriter),
    Shared(Arc<Mutex<Box<dyn Rewriter + Send>>>),
}

#[derive(Clone)]
pub struct LanguageModel<'a> {
    reach: Reach<'a>,
    cooling: bool,
}

impl<'a> LanguageModel<'a> {
    pub fn new(rewriter: &'a dyn Rewriter, cooling: bool) -> LanguageModel<'a> {
        LanguageModel {
            reach: Reach::Borrowed(rewriter),
            cooling,
        }
    }

    pub fn cooling(&self) -> bool {
        self.cooling
    }

    pub fn rewrite_timed(&self, system: &str, user: &str) -> Result<(String, ModelTime)> {
        match &self.reach {
            Reach::Borrowed(rewriter) => rewriter.rewrite_timed(system, user),
            Reach::Shared(rewriter) => rewriter
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .rewrite_timed(system, user),
        }
    }

    pub fn shared(&self) -> Option<SharedModel> {
        let rewriter = match &self.reach {
            Reach::Borrowed(rewriter) => Arc::new(Mutex::new(rewriter.share()?)),
            Reach::Shared(rewriter) => Arc::clone(rewriter),
        };
        Some(SharedModel {
            rewriter,
            cooling: self.cooling,
        })
    }
}

pub struct SharedModel {
    rewriter: Arc<Mutex<Box<dyn Rewriter + Send>>>,
    cooling: bool,
}

impl SharedModel {
    pub fn reach(&self) -> LanguageModel<'static> {
        LanguageModel {
            reach: Reach::Shared(Arc::clone(&self.rewriter)),
            cooling: self.cooling,
        }
    }
}
