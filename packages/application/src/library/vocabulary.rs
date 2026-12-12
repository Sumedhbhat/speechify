use super::{Library, Snippet, Suggestion, Word};
use speechify_core::Result;

impl Library {
    pub fn dictionary(&self) -> Result<Vec<Word>> {
        self.store().dictionary()
    }

    pub fn add_word(&self, heard: &str, term: &str) -> Result<()> {
        self.store().add_word(heard, term, "manual", self.now()).map(|_| ())
    }

    pub fn remove_word(&self, id: i64) -> Result<()> {
        self.store().remove_word(id)
    }

    pub fn suggestions(&self) -> Result<Vec<Suggestion>> {
        self.store().suggestions()
    }

    pub fn resolve_suggestion(&self, id: i64, accept: bool) -> Result<()> {
        self.store().resolve_suggestion(id, accept, "teacher", self.now())
    }

    pub fn snippets(&self) -> Result<Vec<Snippet>> {
        self.store().snippets()
    }

    pub fn save_snippet(&self, id: Option<i64>, trigger: &str, expansion: &str) -> Result<i64> {
        self.store().save_snippet(id, trigger, expansion)
    }

    pub fn delete_snippet(&self, id: i64) -> Result<()> {
        self.store().delete_snippet(id)
    }
}
