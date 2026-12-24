use super::{Dictation, Replacement};
use crate::library::Library;
use crate::storage::Recordings;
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
        let recordings = Recordings::new(self.audio_dir());
        for audio in self.store().delete_dictations(ids)? {
            recordings.delete(&audio);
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
        Ok(Recordings::new(self.audio_dir()).playable(&audio).ok())
    }
}
