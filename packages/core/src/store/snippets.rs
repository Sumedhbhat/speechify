use super::{Store, MAX_EXPANSION, MAX_TERM};
use crate::{err, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub id: i64,
    pub trigger: String,
    pub expansion: String,
    pub hits: u32,
}

impl Store {
    pub fn snippets(&self) -> Result<Vec<Snippet>> {
        let mut statement = self
            .conn
            .prepare("SELECT id, trigger, expansion, hits FROM snippets ORDER BY trigger COLLATE NOCASE")
            .map_err(err)?;
        let rows = statement
            .query_map([], |row| {
                Ok(Snippet {
                    id: row.get(0)?,
                    trigger: row.get(1)?,
                    expansion: row.get(2)?,
                    hits: row.get(3)?,
                })
            })
            .map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }

    pub fn save_snippet(&self, id: Option<i64>, trigger: &str, expansion: &str) -> Result<i64> {
        let trigger = trigger.trim();
        if trigger.is_empty() || expansion.trim().is_empty() {
            return Err("A snippet needs both a phrase and its text".into());
        }
        if trigger.chars().count() > MAX_TERM {
            return Err(format!("The phrase can be at most {MAX_TERM} characters"));
        }
        if expansion.chars().count() > MAX_EXPANSION {
            return Err(format!("Snippet text can be at most {MAX_EXPANSION} characters"));
        }
        let taken: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM snippets WHERE trigger = ?1 COLLATE NOCASE",
                [trigger],
                |row| row.get(0),
            )
            .optional()
            .map_err(err)?;
        if taken.is_some_and(|other| Some(other) != id) {
            return Err(format!("There is already a snippet for \"{trigger}\""));
        }
        match id {
            Some(id) => {
                self.conn
                    .execute(
                        "UPDATE snippets SET trigger = ?2, expansion = ?3 WHERE id = ?1",
                        params![id, trigger, expansion],
                    )
                    .map_err(err)?;
                Ok(id)
            }
            None => {
                self.conn
                    .execute(
                        "INSERT INTO snippets (trigger, expansion) VALUES (?1, ?2)",
                        params![trigger, expansion],
                    )
                    .map_err(err)?;
                Ok(self.conn.last_insert_rowid())
            }
        }
    }

    pub fn delete_snippet(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM snippets WHERE id = ?1", [id])
            .map_err(err)?;
        Ok(())
    }
}
