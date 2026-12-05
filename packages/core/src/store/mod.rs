mod attempts;
mod dictations;
mod dictionary;
mod examples;
mod notes;
mod replacements;
mod retention;
mod review;
mod schema;
mod snippets;
mod suggestions;

use crate::context::{Category, Rule};
use crate::settings::Settings;
use crate::{err, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

pub use attempts::{Attempt, Ending};
pub use dictations::{Dictation, Outcome};
pub use dictionary::Word;
pub use notes::Note;
pub use replacements::Rules;
#[cfg_attr(feature = "fakes", visibility::make(pub))]
use schema::{add_column, SCHEMA};
pub use snippets::Snippet;
pub use suggestions::Suggestion;

/// Wall-clock time supplied by the shell so the core stays deterministic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub now: i64,
    pub offset_min: i32,
}

fn category_name(category: Category) -> String {
    serde_json::to_value(category)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn category_parse(name: &str) -> Category {
    serde_json::from_value(serde_json::Value::String(name.into())).unwrap_or_default()
}

pub const MAX_TERM: usize = 60;
pub const MAX_EXPANSION: usize = 4000;

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        Self::init(Connection::open(path).map_err(err)?)
    }

    pub fn memory() -> Store {
        Self::init(Connection::open_in_memory().expect("SQLite can always open memory")).expect("the schema is valid")
    }

    fn init(conn: Connection) -> Result<Store> {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
            .map_err(err)?;
        conn.execute_batch(SCHEMA).map_err(err)?;
        add_column(&conn, "heard", "TEXT NOT NULL DEFAULT '[]'")?;
        add_column(&conn, "trace", "TEXT NOT NULL DEFAULT '[]'")?;
        add_column(&conn, "steps", "TEXT NOT NULL DEFAULT '[]'")?;
        Ok(Store { conn })
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM kv WHERE key = ?1", [key], |row| row.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2",
                params![key, value],
            )
            .map_err(err)?;
        Ok(())
    }

    /// Unreadable or missing settings fall back to defaults rather than
    /// stopping the app from starting.
    pub fn settings(&self) -> Settings {
        self.get("settings")
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.set("settings", &serde_json::to_string(settings).map_err(err)?)
    }

    pub fn rules(&self) -> Vec<Rule> {
        self.get("rules")
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    pub fn save_rules(&self, rules: &[Rule]) -> Result<()> {
        self.set("rules", &serde_json::to_string(rules).map_err(err)?)
    }
}

#[cfg(feature = "fakes")]
impl Store {
    pub fn connection(&self) -> &Connection {
        &self.conn
    }
}
