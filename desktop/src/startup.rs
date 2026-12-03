use crate::models::Models;
use crate::platform::{self, Desktop};
use crate::worker::Shared;
use speechify_application::app::Controller;
use speechify_application::library::Library;
use speechify_core::catalog::Device;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// A short-lived child run by the first start to list compute devices.
/// Registering GPU backends runs driver code that can crash; doing it here
/// keeps a broken driver from taking down the app itself.
pub fn answer_probe(args: &[String]) -> bool {
    let Some(at) = args.iter().position(|arg| arg == "--probe-devices") else {
        return false;
    };
    let dir = PathBuf::from(args.get(at + 1).cloned().unwrap_or_default());
    let devices = speechify_core::native::devices(&dir).unwrap_or_default();
    println!("{}", serde_json::to_string(&devices).unwrap_or_else(|_| "[]".into()));
    true
}

/// Lists compute devices in a child process (`speechify --probe-devices`),
/// so a GPU driver that crashes while registering cannot crash the app. A
/// probe that fails or hangs reports no devices, which picks the CPU models.
fn probe_devices(runtime_dir: &Path) -> Vec<Device> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let Ok(exe) = std::env::current_exe() else { return vec![] };
    let spawned = Command::new(exe)
        .arg("--probe-devices")
        .arg(runtime_dir)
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
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut out);
    }
    serde_json::from_str(out.trim()).unwrap_or_default()
}

/// Where the bundled speech runtime lives. `SPEECHIFY_NATIVE_DIR` overrides
/// it when running from source.
pub fn runtime_dir(app: &AppHandle) -> PathBuf {
    // Only builds from source honour the override; an installed app always
    // loads the runtime it shipped with.
    if let Some(dir) = std::env::var_os("SPEECHIFY_NATIVE_DIR").filter(|_| cfg!(debug_assertions)) {
        return PathBuf::from(dir);
    }
    let bundled = app
        .path()
        .resource_dir()
        .map(|dir| dir.join("resources").join("native"))
        .unwrap_or_default();
    // A debug build run from source also finds the runtime in the source
    // tree. A release build only ever uses its bundled copy; if that is
    // missing, loading fails and names the bundled path.
    if bundled.exists() || !cfg!(debug_assertions) {
        return bundled;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("native")
}

fn data_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    match test_data_dir() {
        Some(dir) => Ok(dir),
        None => app.path().app_data_dir(),
    }
}

pub fn window<'a>(
    app: &'a AppHandle,
    config: &tauri::utils::config::WindowConfig,
) -> tauri::Result<tauri::WebviewWindowBuilder<'a, tauri::Wry, AppHandle>> {
    let builder = tauri::WebviewWindowBuilder::from_config(app, config)?;
    Ok(match test_data_dir() {
        Some(dir) => builder.incognito(true).data_directory(dir.join("webview")),
        None => builder,
    })
}

pub fn log_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    match test_data_dir() {
        Some(dir) => Ok(dir.join("logs")),
        None => app.path().app_log_dir(),
    }
}

#[cfg(feature = "e2e")]
pub fn test_data_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("SPEECHIFY_E2E_DATA_DIR").filter(|dir| !dir.is_empty());
    Some(PathBuf::from(dir.expect("an e2e build needs SPEECHIFY_E2E_DATA_DIR")))
}

#[cfg(not(feature = "e2e"))]
fn test_data_dir() -> Option<PathBuf> {
    None
}

pub fn library(app: &AppHandle) -> Result<Library, Box<dyn std::error::Error>> {
    Ok(Library::open(&data_dir(app)?, platform::clock)?)
}

pub fn controller(app: &AppHandle, state: &Shared) -> speechify_application::Result<Controller<Desktop, Models>> {
    let desktop = Desktop::new(app.clone(), state.library.audio_dir(), state.quitting.clone());
    let models = Models::new(
        state.runtime_dir.clone(),
        state.library.models_dir(),
        state.speech.clone(),
    );
    state
        .library
        .controller(desktop, models, || probe_devices(&state.runtime_dir))
}
