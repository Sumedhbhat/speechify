use super::Store;
use crate::{err, Result};
use rusqlite::params;
use std::time::Duration;

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

impl Store {
    pub fn recordings(&self) -> Result<Vec<(i64, String)>> {
        let mut statement = self
            .conn
            .prepare("SELECT id, audio FROM dictations WHERE audio != '' ORDER BY id")
            .map_err(err)?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(err)?;
        rows.collect::<rusqlite::Result<_>>().map_err(err)
    }

    pub fn reviewed_recordings(&self, before: i64) -> Result<Vec<(i64, String)>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT id, audio FROM dictations WHERE audio != '' AND teacher_raw IS NOT NULL \
                 AND reviewed_at IS NOT NULL AND created_at < ?1 ORDER BY id",
            )
            .map_err(err)?;
        let rows = statement
            .query_map([before], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(err)?;
        rows.collect::<rusqlite::Result<_>>().map_err(err)
    }

    pub fn forget_recording(&self, id: i64, name: &str) -> Result<bool> {
        let changed = self
            .conn
            .execute(
                "UPDATE dictations SET audio = '' WHERE id = ?1 AND audio = ?2",
                params![id, name],
            )
            .map_err(err)?;
        Ok(changed == 1)
    }

    pub fn rename_recording(&self, id: i64, from: &str, to: &str) -> Result<bool> {
        self.conn.execute_batch("PRAGMA synchronous = FULL").map_err(err)?;
        let changed = self.conn.execute(
            "UPDATE dictations SET audio = ?3 WHERE id = ?1 AND audio = ?2",
            params![id, from, to],
        );
        self.conn.execute_batch("PRAGMA synchronous = NORMAL").map_err(err)?;
        Ok(changed.map_err(err)? == 1)
    }

    pub fn checkpoint(&self) -> Result<()> {
        self.conn.busy_timeout(Duration::ZERO).map_err(err)?;
        let checkpointed = self
            .conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get::<_, i64>(0));
        self.conn.busy_timeout(BUSY_TIMEOUT).map_err(err)?;
        match checkpointed.map_err(err)? {
            0 => Ok(()),
            _ => Err("The database is busy; the log is checkpointed next time".into()),
        }
    }
}
