use super::Store;
use crate::format::Replacement;
use crate::{err, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    pub replacements: Vec<Replacement>,
    /// Parallel to `replacements`: (is a snippet, row id).
    origins: Vec<(bool, i64)>,
}

impl Rules {
    /// The rows behind the rules at `fired`: (is a snippet, row id). Rows
    /// stay the same when the dictionary changes; indexes do not.
    pub fn origins_of(&self, fired: &[usize]) -> Vec<(bool, i64)> {
        fired
            .iter()
            .filter_map(|index| self.origins.get(*index).copied())
            .collect()
    }
}

impl Store {
    pub fn replacement_rules(&self) -> Rules {
        let mut rules = Rules {
            replacements: vec![],
            origins: vec![],
        };
        for word in self.dictionary().unwrap_or_default() {
            // A plain word still fixes its own capitalisation: "github" → "GitHub".
            let from = if word.heard.is_empty() { word.term.clone() } else { word.heard };
            rules.replacements.push(Replacement { from, to: word.term });
            rules.origins.push((false, word.id));
        }
        for snippet in self.snippets().unwrap_or_default() {
            rules.replacements.push(Replacement {
                from: snippet.trigger,
                to: snippet.expansion,
            });
            rules.origins.push((true, snippet.id));
        }
        rules
    }

    pub fn record_hits(&self, rules: &Rules, fired: &[usize]) -> Result<()> {
        self.record_origin_hits(&rules.origins_of(fired))
    }

    pub fn record_origin_hits(&self, origins: &[(bool, i64)]) -> Result<()> {
        for (snippet, id) in origins {
            let table = if *snippet { "snippets" } else { "dictionary" };
            self.conn
                .execute(&format!("UPDATE {table} SET hits = hits + 1 WHERE id = ?1"), [id])
                .map_err(err)?;
        }
        Ok(())
    }
}
