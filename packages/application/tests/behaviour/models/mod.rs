mod downloads;
mod rewrite;
mod speech;

use serde_json::{json, Value};
use speechify_application::models::Progress;

pub fn progress(id: &str, done: u64, total: u64, finished: bool, error: &str) -> Value {
    json!({"id": id, "done": done, "total": total, "finished": finished, "error": error})
}

pub fn seen(updates: &[Progress]) -> Vec<Value> {
    updates
        .iter()
        .map(|update| serde_json::to_value(update).unwrap())
        .collect()
}
