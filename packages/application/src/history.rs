use crate::insights::{self, Insights};
use crate::library::Library;
pub use speechify_core::format::Replacement;
pub use speechify_core::store::Dictation;
use speechify_core::{teacher, Result};

const PAGE_LIMIT: u32 = 500;

impl Library {
    pub fn history(&self, search: &str, limit: u32, offset: u32) -> Result<Vec<Dictation>> {
        self.store().history(search, limit.min(PAGE_LIMIT), offset)
    }

    pub fn edit_dictation(&self, id: i64, text: &str) -> Result<Vec<Replacement>> {
        let store = self.store();
        teacher::learn_from_edit(&store, &store.settings(), id, text, self.now())
    }

    pub fn delete_dictations(&self, ids: Option<&[i64]>) -> Result<()> {
        for audio in self.store().delete_dictations(ids)? {
            let _ = std::fs::remove_file(self.audio_dir().join(audio));
        }
        Ok(())
    }

    pub fn flag_dictation(&self, id: i64, flagged: bool) -> Result<()> {
        self.store().set_flagged(id, flagged)
    }

    pub fn recording(&self, id: i64) -> Result<Option<Vec<u8>>> {
        let audio = self.store().dictation(id)?.audio;
        if audio.is_empty() {
            return Ok(None);
        }
        Ok(std::fs::read(self.audio_dir().join(audio)).ok())
    }

    pub fn insights(&self) -> Result<Insights> {
        let dictations = self.store().all()?;
        Ok(insights::compute(&dictations, self.now()))
    }
}

#[cfg(test)]
#[path = "../tests/unit/history.rs"]
mod tests;
