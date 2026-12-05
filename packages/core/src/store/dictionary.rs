use super::{Clock, Store, MAX_TERM};
use crate::{err, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    pub id: i64,
    pub heard: String,
    pub term: String,
    /// "manual", "edit" (learned from a correction) or "teacher".
    pub source: String,
    pub hits: u32,
}

impl Store {
    pub fn dictionary(&self) -> Result<Vec<Word>> {
        let mut statement = self
            .conn
            .prepare("SELECT id, heard, term, source, hits FROM dictionary ORDER BY term COLLATE NOCASE, heard")
            .map_err(err)?;
        let rows = statement
            .query_map([], |row| {
                Ok(Word {
                    id: row.get(0)?,
                    heard: row.get(1)?,
                    term: row.get(2)?,
                    source: row.get(3)?,
                    hits: row.get(4)?,
                })
            })
            .map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }

    pub(super) fn forgotten_key(heard: &str, term: &str) -> String {
        format!("{}\u{1}{}", heard.trim().to_lowercase(), term.trim().to_lowercase())
    }

    pub fn is_forgotten(&self, heard: &str, term: &str) -> bool {
        self.conn
            .query_row(
                "SELECT 1 FROM forgotten WHERE key = ?1",
                [Self::forgotten_key(heard, term)],
                |_| Ok(()),
            )
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    /// Adds a word, or a correction when `heard` is given. Learned entries
    /// (`source` other than "manual") are skipped if the user deleted them before.
    pub fn add_word(&self, heard: &str, term: &str, source: &str, clock: Clock) -> Result<bool> {
        let (heard, term) = (heard.trim().to_lowercase(), term.trim());
        if term.is_empty() {
            return Err("Enter a word".into());
        }
        if term.chars().count() > MAX_TERM || heard.chars().count() > MAX_TERM {
            return Err(format!("Dictionary entries can be at most {MAX_TERM} characters"));
        }
        if heard == term.to_lowercase() && heard == term {
            return Err("The correction is the same as the original".into());
        }
        if source == "manual" {
            self.conn
                .execute(
                    "DELETE FROM forgotten WHERE key = ?1",
                    [Self::forgotten_key(&heard, term)],
                )
                .map_err(err)?;
        } else if self.is_forgotten(&heard, term) {
            return Ok(false);
        }
        let added = self
            .conn
            .execute(
                "INSERT OR IGNORE INTO dictionary (heard, term, source, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![heard, term, source, clock.now],
            )
            .map_err(err)?;
        Ok(added > 0)
    }

    pub fn remove_word(&self, id: i64) -> Result<()> {
        let found: Option<(String, String)> = self
            .conn
            .query_row("SELECT heard, term FROM dictionary WHERE id = ?1", [id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()
            .map_err(err)?;
        if let Some((heard, term)) = found {
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO forgotten (key) VALUES (?1)",
                    [Self::forgotten_key(&heard, &term)],
                )
                .map_err(err)?;
            self.conn
                .execute("DELETE FROM dictionary WHERE id = ?1", [id])
                .map_err(err)?;
        }
        Ok(())
    }

    pub fn vocabulary(&self) -> Vec<String> {
        let mut terms: Vec<String> = Vec::new();
        for word in self.dictionary().unwrap_or_default() {
            if !terms.contains(&word.term) {
                terms.push(word.term);
            }
        }
        terms
    }
}
