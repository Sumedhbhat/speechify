use super::Store;
use crate::{err, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    #[default]
    Silent,
    Nothing,
    Failed,
    Cancelled,
}

impl Ending {
    fn name(self) -> &'static str {
        match self {
            Ending::Silent => "silent",
            Ending::Nothing => "nothing",
            Ending::Failed => "failed",
            Ending::Cancelled => "cancelled",
        }
    }

    fn parse(name: &str) -> Ending {
        match name {
            "nothing" => Ending::Nothing,
            "failed" => Ending::Failed,
            "cancelled" => Ending::Cancelled,
            _ => Ending::Silent,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Attempt {
    pub id: i64,
    pub created_at: i64,
    pub offset_min: i32,
    pub ending: Ending,
    pub duration_ms: u32,
    pub error: String,
    pub trace: Vec<crate::trace::Span>,
}

impl Store {
    pub fn add_attempt(&self, attempt: &Attempt) -> Result<i64> {
        self.conn
            .execute(
                "INSERT INTO attempts (created_at, offset_min, ending, duration_ms, error, trace) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    attempt.created_at,
                    attempt.offset_min,
                    attempt.ending.name(),
                    attempt.duration_ms,
                    attempt.error,
                    serde_json::to_string(&attempt.trace).map_err(err)?
                ],
            )
            .map_err(err)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn attempts(&self, limit: u32) -> Result<Vec<Attempt>> {
        let mut statement = self
            .conn
            .prepare("SELECT id, created_at, offset_min, ending, duration_ms, error, trace FROM attempts ORDER BY id DESC LIMIT ?1")
            .map_err(err)?;
        let rows = statement
            .query_map([limit], |row| {
                Ok(Attempt {
                    id: row.get(0)?,
                    created_at: row.get(1)?,
                    offset_min: row.get(2)?,
                    ending: Ending::parse(&row.get::<_, String>(3)?),
                    duration_ms: row.get(4)?,
                    error: row.get(5)?,
                    trace: serde_json::from_str(&row.get::<_, String>(6)?).unwrap_or_default(),
                })
            })
            .map_err(err)?;
        rows.collect::<rusqlite::Result<_>>().map_err(err)
    }
}
