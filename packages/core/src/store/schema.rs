use crate::{err, Result};
use rusqlite::Connection;

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS dictations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at INTEGER NOT NULL,
    offset_min INTEGER NOT NULL,
    app TEXT NOT NULL, process TEXT NOT NULL, title TEXT NOT NULL, category TEXT NOT NULL,
    command INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL, speech_ms INTEGER NOT NULL,
    raw TEXT NOT NULL, text TEXT NOT NULL, words INTEGER NOT NULL,
    rewritten INTEGER NOT NULL, speech_model TEXT NOT NULL, rewrite_model TEXT NOT NULL,
    asr_ms INTEGER NOT NULL, rewrite_ms INTEGER NOT NULL, total_ms INTEGER NOT NULL,
    outcome TEXT NOT NULL, fixes INTEGER NOT NULL, audio TEXT NOT NULL,
    edited TEXT, teacher_raw TEXT, teacher_text TEXT, teacher_wer REAL, reviewed_at INTEGER,
    flagged INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS dictations_time ON dictations (created_at);
CREATE TABLE IF NOT EXISTS attempts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at INTEGER NOT NULL, offset_min INTEGER NOT NULL,
    ending TEXT NOT NULL, duration_ms INTEGER NOT NULL, error TEXT NOT NULL, trace TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS dictionary (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    heard TEXT NOT NULL, term TEXT NOT NULL, source TEXT NOT NULL,
    hits INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL,
    UNIQUE (heard, term)
);
CREATE TABLE IF NOT EXISTS forgotten (key TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS snippets (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    trigger TEXT NOT NULL UNIQUE, expansion TEXT NOT NULL, hits INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS notes (
    id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, body TEXT NOT NULL, updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS suggestions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    heard TEXT NOT NULL, term TEXT NOT NULL, count INTEGER NOT NULL, status TEXT NOT NULL DEFAULT 'open',
    UNIQUE (heard, term)
);
CREATE TABLE IF NOT EXISTS examples (
    id INTEGER PRIMARY KEY AUTOINCREMENT, category TEXT NOT NULL, raw TEXT NOT NULL, gold TEXT NOT NULL, created_at INTEGER NOT NULL
);
";

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn add_column(conn: &Connection, column: &str, definition: &str) -> Result<()> {
    let present = conn
        .prepare("SELECT 1 FROM pragma_table_info('dictations') WHERE name = ?1")
        .and_then(|mut query| query.exists([column]))
        .map_err(err)?;
    if !present {
        conn.execute(&format!("ALTER TABLE dictations ADD COLUMN {column} {definition}"), [])
            .map_err(err)?;
    }
    Ok(())
}
