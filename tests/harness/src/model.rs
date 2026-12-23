use crate::http;
use speechify_core::ModelFile;
use std::fs::File;
use std::io::Read;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

pub fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.build/models")
}

pub fn path() -> PathBuf {
    ModelFile::reference().ensure(&folder(), |_, _| {}).unwrap()
}

const FIRST_PART: u64 = 1 << 20;

type Gate = Arc<(Mutex<bool>, Condvar)>;

pub struct ModelServer {
    pub url: String,
    gate: Gate,
}

impl ModelServer {
    pub fn serving(file: PathBuf) -> ModelServer {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
        let gate = Gate::default();
        let held = Arc::clone(&gate);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                serve(stream, &file, &held);
            }
        });
        ModelServer { url, gate }
    }

    pub fn let_through(&self) {
        *self.gate.0.lock().unwrap() = true;
        self.gate.1.notify_all();
    }
}

fn serve(mut stream: TcpStream, file: &Path, gate: &Gate) {
    if http::read(&stream).is_none() {
        return;
    }
    let Ok(mut model) = File::open(file) else {
        http::respond(&mut stream, 500, "null");
        return;
    };
    let length = model.metadata().map(|metadata| metadata.len()).ok();
    if http::head(&mut stream, 200, "application/octet-stream", length).is_err()
        || std::io::copy(&mut (&mut model).take(FIRST_PART), &mut stream).is_err()
    {
        return;
    }
    let (open, opened) = &**gate;
    drop(opened.wait_while(open.lock().unwrap(), |open| !*open).unwrap());
    let _ = std::io::copy(&mut model, &mut stream);
}
