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
mod tests {
    use crate::library::tests::{clock, library};
    use speechify_core::testing::dictation;

    #[test]
    fn lists_edits_flags_and_deletes_dictations_with_their_recordings() {
        let library = library("history");
        let store = library.connect().unwrap();
        let mut spoken = dictation("hello there", "Slack", clock().now - 60);
        spoken.audio = "one.wav".into();
        let first = store.add_dictation(&spoken).unwrap();
        let second = store
            .add_dictation(&dictation("again", "Mail", clock().now - 30))
            .unwrap();
        std::fs::create_dir_all(library.audio_dir()).unwrap();
        std::fs::write(library.audio_dir().join("one.wav"), b"RIFF").unwrap();

        assert_eq!(library.history("", 10, 0).unwrap().len(), 2);
        assert_eq!(library.history("hello", 10, 0).unwrap()[0].id, first);
        assert_eq!(
            library.history("", u32::MAX, 1).unwrap().len(),
            1,
            "the limit is capped, not refused"
        );

        assert_eq!(library.recording(first).unwrap(), Some(b"RIFF".to_vec()));
        assert_eq!(library.recording(second).unwrap(), None, "nothing was kept");
        assert!(library.recording(999).is_err());

        library.flag_dictation(second, true).unwrap();
        assert!(store.dictation(second).unwrap().flagged);

        library.edit_dictation(second, "Again!").unwrap();
        assert_eq!(store.dictation(second).unwrap().edited.as_deref(), Some("Again!"));

        assert_eq!(library.insights().unwrap().dictations, 2);

        library.delete_dictations(Some(&[first])).unwrap();
        assert!(!library.audio_dir().join("one.wav").exists());
        assert_eq!(library.recording(second).unwrap(), None);
        library.delete_dictations(None).unwrap();
        assert!(library.history("", 10, 0).unwrap().is_empty());
    }

    #[test]
    fn a_recording_missing_from_disk_reads_as_none() {
        let library = library("history-missing");
        let mut spoken = dictation("gone", "Slack", clock().now);
        spoken.audio = "gone.wav".into();
        let id = library.connect().unwrap().add_dictation(&spoken).unwrap();
        assert_eq!(library.recording(id).unwrap(), None);
    }
}
