use super::LIMIT;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

pub fn crash_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .home_dir()
        .ok()
        .map(|home| home.join("Library/Logs/DiagnosticReports"))
}

fn summarize_crash(bytes: &[u8]) -> Option<serde_json::Value> {
    let split = bytes.iter().position(|byte| *byte == b'\n')?;
    let report: serde_json::Value = serde_json::from_slice(&bytes[split + 1..]).ok()?;
    let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().chars().take(256).collect::<String>();
    let frames: Vec<_> = report["threads"]
        .as_array()?
        .iter()
        .filter(|thread| thread["triggered"] == true)
        .flat_map(|thread| thread["frames"].as_array().into_iter().flatten())
        .take(64)
        .map(|frame| {
            let image = frame["imageIndex"]
                .as_u64()
                .and_then(|index| report["usedImages"].get(index as usize));
            serde_json::json!({
                "symbol": text(&frame["symbol"]),
                "library": image.map(|image| text(&image["name"])).unwrap_or_default(),
                "image_offset": frame["imageOffset"].as_u64(),
            })
        })
        .collect();
    Some(serde_json::json!({
        "captured_at": text(&report["captureTime"]),
        "pid": report["pid"].as_u64(),
        "app_version": text(&report["bundleInfo"]["CFBundleShortVersionString"]),
        "signal": text(&report["exception"]["signal"]),
        "exception": text(&report["exception"]["type"]),
        "frames": frames,
    }))
}

pub(super) fn crash_summaries(dir: Option<&Path>) -> Vec<serde_json::Value> {
    let Some(dir) = dir else { return vec![] };
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with("speechify-") && name.ends_with(".ips"))
        })
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    paths
        .into_iter()
        .rev()
        .take(64)
        .filter_map(|path| {
            let mut bytes = Vec::new();
            File::open(path)
                .ok()?
                .take(2 * LIMIT + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            if bytes.len() as u64 > 2 * LIMIT {
                return None;
            }
            summarize_crash(&bytes)
        })
        .take(3)
        .collect()
}
