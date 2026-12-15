use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

pub const LINE: &str = "sidecar://line";
pub const EXIT: &str = "sidecar://exit";

pub struct Sidecar {
    stdin: Mutex<ChildStdin>,
}

pub fn spawn(app: &AppHandle) -> tauri::Result<()> {
    let models = app.path().app_data_dir()?.join("models");
    let mut child = Command::new("node")
        .arg(program())
        .env("SPEECHIFY_MODELS", models)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let missing = |pipe| std::io::Error::other(format!("the sidecar has no {pipe}"));
    let stdout = child.stdout.take().ok_or_else(|| missing("stdout"))?;
    let stdin = child.stdin.take().ok_or_else(|| missing("stdin"))?;
    app.manage(Sidecar {
        stdin: Mutex::new(stdin),
    });
    let app = app.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Err(error) = app.emit(LINE, line) {
                eprintln!("speechify: the window missed a line: {error}");
            }
        }
        let code = child.wait().ok().and_then(|status| status.code());
        let _ = app.emit(EXIT, code);
    });
    Ok(())
}

fn program() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sidecar/src/main.ts")
}

#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "Tauri passes managed state by value")]
pub fn send(sidecar: State<'_, Sidecar>, line: String) -> Result<(), String> {
    let mut stdin = sidecar.stdin.lock().map_err(|error| error.to_string())?;
    writeln!(stdin, "{line}").map_err(|error| error.to_string())
}
