use super::{category_name, Clock, Store};
use crate::context::Category;
use crate::{err, Result};
use rusqlite::params;

impl Store {
    /// Keeps a worked example (what was heard → the ideal text) for the
    /// everyday model's prompt. Only the newest 200 are kept.
    pub fn add_example(&self, category: Category, raw: &str, gold: &str, clock: Clock) -> Result<()> {
        self.remove_example(raw, None)?;
        self.conn
            .execute(
                "INSERT INTO examples (category, raw, gold, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![category_name(category), raw, gold, clock.now],
            )
            .map_err(err)?;
        self.conn
            .execute(
                "DELETE FROM examples WHERE id NOT IN (SELECT id FROM examples ORDER BY id DESC LIMIT 200)",
                [],
            )
            .map_err(err)?;
        Ok(())
    }

    pub(crate) fn remove_example(&self, raw: &str, gold: Option<&str>) -> Result<bool> {
        self.conn
            .execute(
                "DELETE FROM examples WHERE raw = ?1 AND (?2 IS NULL OR gold = ?2)",
                params![raw, gold],
            )
            .map(|count| count > 0)
            .map_err(err)
    }

    pub fn examples(&self, category: Category, limit: usize) -> Vec<(String, String)> {
        let query = "SELECT raw, gold FROM examples ORDER BY category = ?1 DESC, id DESC LIMIT ?2";
        let read = || -> rusqlite::Result<Vec<(String, String)>> {
            let mut statement = self.conn.prepare(query)?;
            let rows = statement.query_map(params![category_name(category), limit as i64], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
            rows.collect()
        };
        read().unwrap_or_default()
    }
}
