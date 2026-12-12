use super::{Clock, Dictation, Store};
use crate::{err, Result};
use rusqlite::params;

impl Store {
    pub fn pending_review(&self, limit: usize) -> Result<Vec<Dictation>> {
        self.select(
            "WHERE reviewed_at IS NULL AND audio != '' AND outcome IN ('pasted', 'copied') ORDER BY id LIMIT ?1",
            params![limit as i64],
        )
    }

    pub fn save_review(
        &self,
        id: i64,
        teacher_raw: &str,
        teacher_text: &str,
        word_error_rate: f64,
        clock: Clock,
    ) -> Result<()> {
        self.conn
            .execute("UPDATE dictations SET teacher_raw = ?2, teacher_text = ?3, teacher_wer = ?4, reviewed_at = ?5 WHERE id = ?1", params![id, teacher_raw, teacher_text, word_error_rate, clock.now])
            .map_err(err)?;
        Ok(())
    }

    pub fn skip_review(&self, id: i64, clock: Clock) -> Result<()> {
        self.conn
            .execute(
                "UPDATE dictations SET reviewed_at = ?2 WHERE id = ?1",
                params![id, clock.now],
            )
            .map_err(err)?;
        Ok(())
    }
}
