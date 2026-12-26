use crate::text::Term;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Deserialize)]
struct DeviceTable {
    #[serde(default)]
    entries: Vec<Learned>,
}

#[derive(Clone, Deserialize)]
struct Learned {
    #[serde(default)]
    heard: String,
    written: String,
    #[serde(default)]
    at: u64,
    #[serde(default)]
    removed: bool,
}

impl Learned {
    fn key(&self) -> String {
        let said = if self.heard.trim().is_empty() { &self.written } else { &self.heard };
        said.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
    }
}

pub fn merged(folder: &Path) -> Vec<Term> {
    let mut winners: BTreeMap<String, ((u64, String), Learned)> = BTreeMap::new();
    for (device, table) in device_tables(folder) {
        for entry in table.entries {
            let rank = (entry.at, device.clone());
            let key = entry.key();
            if winners.get(&key).is_none_or(|(best, _)| rank > *best) {
                winners.insert(key, (rank, entry));
            }
        }
    }
    let mut terms: BTreeMap<String, Term> = BTreeMap::new();
    for (_, entry) in winners.into_values().filter(|(_, entry)| !entry.removed) {
        let term = terms.entry(entry.written.clone()).or_insert_with(|| Term {
            written: entry.written.clone(),
            heard: Vec::new(),
        });
        if !entry.heard.trim().is_empty() {
            term.heard.push(entry.heard);
        }
    }
    terms.into_values().collect()
}

fn device_tables(folder: &Path) -> Vec<(String, DeviceTable)> {
    let Ok(listing) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut tables: Vec<(String, DeviceTable)> = listing
        .filter_map(|item| item.ok().map(|item| item.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
        .filter_map(|path| {
            let device = path.file_stem()?.to_string_lossy().into_owned();
            let saved = std::fs::read(&path).ok()?;
            match serde_json::from_slice::<DeviceTable>(&saved) {
                Ok(table) => Some((device, table)),
                Err(error) => {
                    eprintln!("speechify: skipped {} ({error})", path.display());
                    None
                }
            }
        })
        .collect();
    tables.sort_by(|a, b| a.0.cmp(&b.0));
    tables
}
