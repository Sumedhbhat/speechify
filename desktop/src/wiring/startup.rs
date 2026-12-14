use super::{Desktop, Models};
use crate::worker::Shared;
use speechify_application::dictation::Controller;
use speechify_application::library::Library;
use speechify_core::catalog::Device;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Registering GPU backends runs driver code that can crash the process.
pub fn answer_probe(args: &[String]) -> bool {
    if !args.iter().any(|arg| arg == "--probe-devices") {
        return false;
    }
    let devices = speechify_core::native::devices().unwrap_or_default();
    println!("{}", serde_json::to_string(&devices).unwrap_or_else(|_| "[]".into()));
    true
}

fn probe_devices() -> Vec<Device> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let Ok(exe) = std::env::current_exe() else { return vec![] };
    let spawned = Command::new(exe)
        .arg("--probe-devices")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else { return vec![] };
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return vec![];
            }
        }
    }
    let mut probe_output = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut probe_output);
    }
    serde_json::from_str(probe_output.trim()).unwrap_or_default()
}

pub fn library(app: &AppHandle) -> Result<Library, Box<dyn std::error::Error>> {
    Ok(Library::open(&app.path().app_data_dir()?, super::clock)?)
}

pub fn controller(app: &AppHandle, state: &Shared) -> speechify_application::Result<Controller<Desktop, Models>> {
    let desktop = Desktop::new(app.clone(), state.library.audio_dir(), state.quitting.clone());
    let detector = app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("resources")
        .join(speechify_core::native::DETECTOR_FILE);
    // Integration test binaries live in deps/, outside Tauri's resource lookup.
    #[cfg(debug_assertions)]
    let detector = if detector.is_file() {
        detector
    } else {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../packages/core/resources")
            .join(speechify_core::native::DETECTOR_FILE)
    };
    let models = Models::new(detector, state.library.models_dir(), state.speech.clone());
    state.library.controller(desktop, models, probe_devices)
}
