use super::{Clock, Store};
use crate::{err, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub updated_at: i64,
}

impl Store {
    pub fn notes(&self) -> Result<Vec<Note>> {
        let mut statement = self
            .conn
            .prepare("SELECT id, title, body, updated_at FROM notes ORDER BY updated_at DESC, id DESC")
            .map_err(err)?;
        let rows = statement
            .query_map([], |row| {
                Ok(Note {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    body: row.get(2)?,
                    updated_at: row.get(3)?,
                })
            })
            .map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }

    pub fn save_note(&self, id: Option<i64>, title: &str, body: &str, clock: Clock) -> Result<i64> {
        match id {
            Some(id) => {
                self.conn
                    .execute(
                        "UPDATE notes SET title = ?2, body = ?3, updated_at = ?4 WHERE id = ?1",
                        params![id, title, body, clock.now],
                    )
                    .map_err(err)?;
                Ok(id)
            }
            None => {
                self.conn
                    .execute(
                        "INSERT INTO notes (title, body, updated_at) VALUES (?1, ?2, ?3)",
                        params![title, body, clock.now],
                    )
                    .map_err(err)?;
                Ok(self.conn.last_insert_rowid())
            }
        }
    }

    pub fn delete_note(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM notes WHERE id = ?1", [id])
            .map_err(err)?;
        Ok(())
    }
}
