use super::{Library, Note};
use speechify_core::Result;

impl Library {
    pub fn notes(&self) -> Result<Vec<Note>> {
        self.store().notes()
    }

    pub fn save_note(&self, id: Option<i64>, title: &str, body: &str) -> Result<i64> {
        self.store().save_note(id, title, body, self.now())
    }

    pub fn delete_note(&self, id: i64) -> Result<()> {
        self.store().delete_note(id)
    }
}
