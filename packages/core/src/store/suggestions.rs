use super::{Clock, Store};
use crate::{err, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    pub id: i64,
    pub heard: String,
    pub term: String,
    pub count: u32,
}

impl Store {
    /// Counts one more sighting of a correction and returns the new total.
    /// Already-known and forgotten corrections return 0.
    pub fn suggest(&self, heard: &str, term: &str, weight: u32) -> Result<u32> {
        let heard = heard.trim().to_lowercase();
        let known = self
            .dictionary()?
            .iter()
            .any(|word| word.heard == heard && word.term == term);
        if known || self.is_forgotten(&heard, term) {
            return Ok(0);
        }
        self.conn
            .execute(
                "INSERT INTO suggestions (heard, term, count) VALUES (?1, ?2, ?3) ON CONFLICT (heard, term) DO UPDATE SET count = count + ?3",
                params![heard, term, weight],
            )
            .map_err(err)?;
        self.conn
            .query_row(
                "SELECT count FROM suggestions WHERE heard = ?1 AND term = ?2 AND status = 'open'",
                params![heard, term],
                |row| row.get(0),
            )
            .optional()
            .map_err(err)
            .map(|count| count.unwrap_or(0))
    }

    pub fn accept(&self, heard: &str, term: &str, source: &str, clock: Clock) -> Result<()> {
        let heard = heard.trim().to_lowercase();
        self.add_word(&heard, term, source, clock)?;
        let sql = "UPDATE suggestions SET status = 'accepted' WHERE heard = ?1 AND term = ?2";
        self.conn.execute(sql, params![heard, term]).map_err(err)?;
        Ok(())
    }

    pub fn suggestions(&self) -> Result<Vec<Suggestion>> {
        let mut statement = self
            .conn
            .prepare("SELECT id, heard, term, count FROM suggestions WHERE status = 'open' ORDER BY count DESC, id")
            .map_err(err)?;
        let rows = statement
            .query_map([], |row| {
                Ok(Suggestion {
                    id: row.get(0)?,
                    heard: row.get(1)?,
                    term: row.get(2)?,
                    count: row.get(3)?,
                })
            })
            .map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }

    pub fn resolve_suggestion(&self, id: i64, accept: bool, source: &str, clock: Clock) -> Result<()> {
        let found: Option<(String, String)> = self
            .conn
            .query_row("SELECT heard, term FROM suggestions WHERE id = ?1", [id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()
            .map_err(err)?;
        let Some((heard, term)) = found else {
            return Ok(());
        };
        if accept {
            self.add_word(&heard, &term, source, clock)?;
        } else {
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO forgotten (key) VALUES (?1)",
                    [Self::forgotten_key(&heard, &term)],
                )
                .map_err(err)?;
        }
        self.conn
            .execute(
                "UPDATE suggestions SET status = ?2 WHERE id = ?1",
                params![id, if accept { "accepted" } else { "rejected" }],
            )
            .map_err(err)?;
        Ok(())
    }
}
