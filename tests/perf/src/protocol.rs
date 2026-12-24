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
