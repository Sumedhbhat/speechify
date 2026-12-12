use super::{Clock, Store};
use crate::settings::Retention;
use crate::{err, Result};
use rusqlite::params;

impl Store {
    pub fn prune(&self, retention: Retention, clock: Clock) -> Result<Vec<String>> {
        self.prune_attempts(retention, clock)?;
        self.delete_dictations(Some(&self.expired(retention, clock)?))
    }

    pub fn prune_attempts(&self, retention: Retention, clock: Clock) -> Result<()> {
        let cutoff = match retention {
            Retention::Keep => return Ok(()),
            Retention::Day => clock.now - 86_400,
            Retention::Never => i64::MAX,
        };
        self.conn
            .execute("DELETE FROM attempts WHERE created_at < ?1", [cutoff])
            .map_err(err)?;
        Ok(())
    }

    pub fn expired(&self, retention: Retention, clock: Clock) -> Result<Vec<i64>> {
        let cutoff = match retention {
            Retention::Keep => return Ok(vec![]),
            Retention::Day => clock.now - 86_400,
            Retention::Never => i64::MAX,
        };
        let old = self.select("WHERE created_at < ?1", params![cutoff])?;
        Ok(old.iter().map(|d| d.id).collect())
    }
}
