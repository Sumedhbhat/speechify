//! Small, synchronous diagnostics: the last completed write survives a native abort.
//! Only fixed stage names and outcomes belong here, never user content or errors.
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const LIMIT: u64 = 1024 * 1024;
static LOG: OnceLock<Mutex<Log>> = OnceLock::new();

struct Log {
    path: PathBuf,
    file: Option<File>,
    bytes: u64,
}

fn open(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

impl Log {
    fn new(path: PathBuf) -> io::Result<Self> {
        let file = open(&path)?;
        let bytes = file.metadata()?.len();
        Ok(Self {
            path,
            file: Some(file),
            bytes,
        })
    }

    fn write(&mut self, line: &str) -> io::Result<()> {
        if self.bytes + line.len() as u64 > LIMIT {
            self.file.take(); // Windows requires closing before renaming.
            let previous = self.path.with_extension("previous.log");
            match std::fs::remove_file(&previous) {
                Ok(()) => (),
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                Err(error) => return Err(error),
            }
            std::fs::rename(&self.path, previous)?;
            self.bytes = 0;
        }
        if self.file.is_none() {
            self.file = Some(open(&self.path)?);
        }
        let file = self.file.as_mut().expect("opened above");
        file.write_all(line.as_bytes())?;
        file.flush()?;
        self.bytes += line.len() as u64;
        Ok(())
    }
}

pub fn init(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let log = Log::new(dir.join("diagnostics.log"))?;
    let _ = LOG.set(Mutex::new(log));
    event("app.start", env!("CARGO_PKG_VERSION"));
    event(
        "app.platform",
        &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    );
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Panic payloads can contain user data. Keep only the source location.
        let location = info
            .location()
            .map(|source_location| {
                format!(
                    "{}:{}",
                    Path::new(source_location.file())
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy(),
                    source_location.line()
                )
            })
            .unwrap_or_default();
        // Never block panic handling behind an in-progress filesystem write.
        if let Some(log) = LOG.get() {
            if let Ok(mut log) = log.try_lock() {
                let _ = log.write(&format_log_entry("panic", &location));
            }
        }
        previous(info);
    }));
    Ok(())
}

pub fn event(stage: &str, outcome: &str) {
    let Some(log) = LOG.get() else { return };
    let failed = if let Ok(mut log) = log.lock() {
        log.write(&format_log_entry(stage, outcome)).is_err()
    } else {
        true
    };
    if failed {
        // stderr may itself be unavailable. Reporting must never panic.
        let _ = writeln!(io::stderr(), "Speechify could not write diagnostics");
    }
}

fn format_log_entry(stage: &str, outcome: &str) -> String {
    let unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let thread = std::thread::current().id();
    format!(
        "{unix_ms} pid={} thread={thread:?} stage={stage} {outcome}\n",
        std::process::id()
    )
}

pub fn trace_duration<T>(stage: &'static str, action: impl FnOnce() -> T) -> T {
    let began = Instant::now();
    event(stage, "begin");
    let result = action();
    event(stage, &format!("end elapsed_ms={}", began.elapsed().as_millis()));
    result
}

pub fn trace_result<T, E>(stage: &'static str, action: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    trace_duration(stage, || {
        let result = action();
        event(stage, if result.is_ok() { "ok" } else { "error" });
        result
    })
}

/// Only these two application-owned files are exported. Reads are capped even
/// if a file was replaced or grew beyond the logger's rotation limit.
fn read_log(path: &Path) -> serde_json::Value {
    let mut bytes = Vec::new();
    match File::open(path).and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes)) {
        Ok(_) => serde_json::json!({
            "status": if bytes.len() as u64 > LIMIT { "truncated" } else { "ok" },
            "content": String::from_utf8_lossy(&bytes[..bytes.len().min(LIMIT as usize)]),
        }),
        Err(error) => serde_json::json!({
            "status": if error.kind() == io::ErrorKind::NotFound { "missing" } else { "unreadable" },
        }),
    }
}

/// Extract native fault evidence without exporting machine identifiers, paths,
/// register values, application-specific messages or the raw crash report.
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

fn crash_summaries(dir: Option<&Path>) -> Vec<serde_json::Value> {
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
        // Bound total I/O even when many recent reports are unusable.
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

pub fn export(log_dir: &Path, downloads: &Path, version: &str, crash_dir: Option<&Path>) -> io::Result<PathBuf> {
    // Match the writer's mutex so rotation cannot split a snapshot across files.
    let guard = LOG.get().map(|log| log.lock());
    let logs = serde_json::json!({
        "diagnostics.previous.log": read_log(&log_dir.join("diagnostics.previous.log")),
        "diagnostics.log": read_log(&log_dir.join("diagnostics.log")),
    });
    drop(guard);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let bundle = serde_json::json!({
        "schema_version": 1,
        "app_version": version,
        "platform": std::env::consts::OS,
        "architecture": std::env::consts::ARCH,
        "exported_at_unix_ms": stamp / 1_000_000,
        "logs": logs,
        "native_crashes": crash_summaries(crash_dir),
        "privacy": "Contains application stage logs and sanitized native crash stacks. No audio, transcripts, clipboard, settings, credentials, machine identifiers or raw macOS crash reports.",
    });
    let path = downloads.join(format!("speechify-diagnostics-{stamp}.json"));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path)?;
    file.write_all(serde_json::to_string_pretty(&bundle)?.as_bytes())?;
    file.flush()?;
    Ok(path)
}

#[cfg(test)]
#[path = "../tests/unit/diagnostics.rs"]
mod tests;
