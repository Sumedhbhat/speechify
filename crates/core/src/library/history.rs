use super::files::read_if_present;
use crate::Result;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Entry {
    pub text: String,
    #[ts(type = "number")]
    pub at: u64,
    pub words: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(skip)]
    pub recording: Option<String>,
}

#[derive(Serialize)]
struct Line<'a> {
    #[serde(flatten)]
    entry: &'a Entry,
    raw: &'a str,
    model: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    audio: Option<&'a str>,
    ms: u64,
}

pub struct Kept<'a> {
    pub text: &'a str,
    pub raw: &'a str,
    pub model: &'a str,
    pub ms: u64,
}

pub fn append(path: &Path, at: u64, kept: &Kept<'_>, audio: Option<&str>, recording: Option<&str>) -> Result<Entry> {
    let entry = Entry {
        text: kept.text.to_string(),
        at,
        words: count_words(kept.text),
        recording: recording.map(str::to_string),
    };
    let line = Line {
        entry: &entry,
        raw: kept.raw,
        model: kept.model,
        audio,
        ms: kept.ms,
    };
    let mut file = OpenOptions::new().create(true).read(true).append(true).open(path)?;
    if !ends_with_newline(&mut file)? {
        file.write_all(b"\n")?;
    }
    writeln!(file, "{}", serde_json::to_string(&line)?)?;
    Ok(entry)
}

pub fn newest(path: &Path, count: usize) -> Result<Vec<Entry>> {
    let Some(saved) = read_if_present(path)? else {
        return Ok(Vec::new());
    };
    let lines = saved.rsplit(|byte| *byte == b'\n');
    Ok(lines
        .filter_map(|line| serde_json::from_slice::<Entry>(line).ok())
        .take(count)
        .collect())
}

pub fn has_recording(path: &Path, recording: &str) -> Result<bool> {
    let Some(saved) = read_if_present(path)? else {
        return Ok(false);
    };
    Ok(saved
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<Entry>(line).ok())
        .any(|entry| entry.recording.as_deref() == Some(recording)))
}

fn ends_with_newline(file: &mut fs::File) -> Result<bool> {
    if file.metadata()?.len() == 0 {
        return Ok(true);
    }
    let mut last = [0u8];
    file.seek(SeekFrom::End(-1))?;
    file.read_exact(&mut last)?;
    Ok(last[0] == b'\n')
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

fn count_words(text: &str) -> u32 {
    u32::try_from(text.split_whitespace().count()).unwrap_or(u32::MAX)
}
