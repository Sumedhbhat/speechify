use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::io::Write;

const PREFIX: &str = "perf ";

pub fn send(readings: &Map<String, Value>) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{PREFIX}{}", Value::Object(readings.clone()));
    let _ = out.flush();
}

pub fn parse(line: &str) -> Option<Map<String, Value>> {
    serde_json::from_str(line.strip_prefix(PREFIX)?).ok()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Reading {
    pub side: String,
    pub round: usize,
    pub slot: usize,
    pub item: String,
    pub metric: String,
    pub value: f64,
}
