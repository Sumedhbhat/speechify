use super::{category_name, category_parse, Store};
use crate::context::Category;
use crate::{err, Result};
use rusqlite::{params, Row};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    #[default]
    Pasted,
    Copied,
    Cancelled,
    Failed,
}

impl Outcome {
    fn name(self) -> &'static str {
        match self {
            Outcome::Pasted => "pasted",
            Outcome::Copied => "copied",
            Outcome::Cancelled => "cancelled",
            Outcome::Failed => "failed",
        }
    }

    fn parse(name: &str) -> Outcome {
        match name {
            "copied" => Outcome::Copied,
            "cancelled" => Outcome::Cancelled,
            "failed" => Outcome::Failed,
            _ => Outcome::Pasted,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Dictation {
    pub id: i64,
    pub created_at: i64,
    pub offset_min: i32,
    pub app: String,
    pub process: String,
    pub title: String,
    pub category: Category,
    pub command: bool,
    pub duration_ms: u32,
    pub speech_ms: u32,
    pub raw: String,
    pub text: String,
    pub words: u32,
    pub rewritten: bool,
    pub speech_model: String,
    pub rewrite_model: String,
    pub asr_ms: u32,
    pub rewrite_ms: u32,
    pub total_ms: u32,
    pub outcome: Outcome,
    pub fixes: u32,
    pub audio: String,
    pub edited: Option<String>,
    pub teacher_raw: Option<String>,
    pub teacher_text: Option<String>,
    pub teacher_wer: Option<f64>,
    pub reviewed_at: Option<i64>,
    pub flagged: bool,
    pub heard: Vec<crate::asr::Heard>,
    pub trace: Vec<crate::trace::Span>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<crate::trace::StepSpan>,
}

const DICTATION_COLUMNS: &str = "id, created_at, offset_min, app, process, title, category, command, duration_ms, speech_ms, raw, text, words, rewritten, speech_model, rewrite_model, asr_ms, rewrite_ms, total_ms, outcome, fixes, audio, edited, teacher_raw, teacher_text, teacher_wer, reviewed_at, flagged, heard, trace";

fn read_dictation(row: &Row) -> rusqlite::Result<Dictation> {
    Ok(Dictation {
        id: row.get(0)?,
        created_at: row.get(1)?,
        offset_min: row.get(2)?,
        app: row.get(3)?,
        process: row.get(4)?,
        title: row.get(5)?,
        category: category_parse(&row.get::<_, String>(6)?),
        command: row.get(7)?,
        duration_ms: row.get(8)?,
        speech_ms: row.get(9)?,
        raw: row.get(10)?,
        text: row.get(11)?,
        words: row.get(12)?,
        rewritten: row.get(13)?,
        speech_model: row.get(14)?,
        rewrite_model: row.get(15)?,
        asr_ms: row.get(16)?,
        rewrite_ms: row.get(17)?,
        total_ms: row.get(18)?,
        outcome: Outcome::parse(&row.get::<_, String>(19)?),
        fixes: row.get(20)?,
        audio: row.get(21)?,
        edited: row.get(22)?,
        teacher_raw: row.get(23)?,
        teacher_text: row.get(24)?,
        teacher_wer: row.get(25)?,
        reviewed_at: row.get(26)?,
        flagged: row.get(27)?,
        heard: serde_json::from_str(&row.get::<_, String>(28)?).unwrap_or_default(),
        trace: serde_json::from_str(&row.get::<_, String>(29)?).unwrap_or_default(),
        steps: vec![],
    })
}

impl Store {
    pub fn add_dictation(&self, dictation: &Dictation) -> Result<i64> {
        self.conn
            .execute(
                "INSERT INTO dictations (created_at, offset_min, app, process, title, category, command, duration_ms, speech_ms, raw, text, words, rewritten, speech_model, rewrite_model, asr_ms, rewrite_ms, total_ms, outcome, fixes, audio, heard, trace, steps)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)",
                params![dictation.created_at, dictation.offset_min, dictation.app, dictation.process, dictation.title, category_name(dictation.category), dictation.command, dictation.duration_ms, dictation.speech_ms, dictation.raw, dictation.text, dictation.words, dictation.rewritten, dictation.speech_model, dictation.rewrite_model, dictation.asr_ms, dictation.rewrite_ms, dictation.total_ms, dictation.outcome.name(), dictation.fixes, dictation.audio, serde_json::to_string(&dictation.heard).map_err(err)?, serde_json::to_string(&dictation.trace).map_err(err)?, serde_json::to_string(&dictation.steps).map_err(err)?],
            )
            .map_err(err)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub(super) fn select(&self, tail: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<Dictation>> {
        let mut statement = self
            .conn
            .prepare(&format!("SELECT {DICTATION_COLUMNS} FROM dictations {tail}"))
            .map_err(err)?;
        let rows = statement.query_map(args, read_dictation).map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }

    pub fn history(&self, search: &str, limit: u32, offset: u32) -> Result<Vec<Dictation>> {
        let like = format!(
            "%{}%",
            search
                .trim()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        self.select(
            "WHERE text LIKE ?1 ESCAPE '\\' OR raw LIKE ?1 ESCAPE '\\' OR app LIKE ?1 ESCAPE '\\' ORDER BY id DESC LIMIT ?2 OFFSET ?3",
            params![like, limit, offset],
        )
    }

    pub fn dictation(&self, id: i64) -> Result<Dictation> {
        self.select("WHERE id = ?1", params![id])?
            .pop()
            .ok_or_else(|| "That dictation no longer exists".to_string())
    }

    pub fn steps(&self, id: i64) -> Result<Vec<crate::trace::StepSpan>> {
        let steps: String = self
            .conn
            .query_row("SELECT steps FROM dictations WHERE id = ?1", params![id], |row| {
                row.get(0)
            })
            .map_err(err)?;
        Ok(serde_json::from_str(&steps).unwrap_or_default())
    }

    pub fn last(&self) -> Option<Dictation> {
        self.select("WHERE text != '' ORDER BY id DESC LIMIT 1", params![])
            .ok()?
            .pop()
    }

    pub fn all(&self) -> Result<Vec<Dictation>> {
        self.select("ORDER BY id", params![])
    }

    pub fn set_outcome(&self, id: i64, outcome: Outcome) -> Result<()> {
        self.conn
            .execute(
                "UPDATE dictations SET outcome = ?2 WHERE id = ?1",
                params![id, outcome.name()],
            )
            .map_err(err)?;
        Ok(())
    }

    /// Records the user's corrected text. An empty or unchanged edit clears it.
    pub fn set_edited(&self, id: i64, text: &str) -> Result<()> {
        let current = self.dictation(id)?;
        let edited = Some(text.trim()).filter(|t| !t.is_empty() && *t != current.text);
        self.conn
            .execute("UPDATE dictations SET edited = ?2 WHERE id = ?1", params![id, edited])
            .map_err(err)?;
        Ok(())
    }

    pub fn set_flagged(&self, id: i64, flagged: bool) -> Result<()> {
        self.conn
            .execute("UPDATE dictations SET flagged = ?2 WHERE id = ?1", params![id, flagged])
            .map_err(err)?;
        Ok(())
    }

    pub fn delete_dictations(&self, ids: Option<&[i64]>) -> Result<Vec<String>> {
        let transaction = self.conn.unchecked_transaction().map_err(err)?;
        let rows = match ids {
            Some(ids) => {
                let mut rows = Vec::new();
                for id in ids {
                    rows.extend(self.select("WHERE id = ?1", params![id])?);
                }
                rows
            }
            None => {
                self.conn.execute("DELETE FROM attempts", []).map_err(err)?;
                self.all()?
            }
        };
        for row in &rows {
            self.conn
                .execute("DELETE FROM dictations WHERE id = ?1", [row.id])
                .map_err(err)?;
        }
        transaction.commit().map_err(err)?;
        Ok(rows
            .into_iter()
            .map(|row| row.audio)
            .filter(|audio| !audio.is_empty())
            .collect())
    }
}
