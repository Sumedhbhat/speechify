use crate::Hold;
use crate::http;
use speechify_core::ModelFile;
use std::fs::File;
use std::io::Read;
use std::net::TcpStream;
use std::path::{Path, PathBuf};

pub const FOLDER: &str = "SPEECHIFY_TEST_MODELS";

pub fn folder() -> PathBuf {
    std::env::var_os(FOLDER).map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.build/models"),
        PathBuf::from,
    )
}

pub fn path() -> PathBuf {
    ModelFile::reference().ensure(&folder(), |_, _| {}).unwrap()
}

const FIRST_PART: u64 = 1 << 20;

pub struct ModelServer {
    pub url: String,
    hold: Hold,
}

impl ModelServer {
    pub fn serving(file: PathBuf) -> ModelServer {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
        let hold = Hold::default();
        let held = hold.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                serve(stream, &file, &held);
            }
        });
        ModelServer { url, hold }
    }

    pub fn let_through(&self) {
        self.hold.release();
    }
}

fn serve(mut stream: TcpStream, file: &Path, hold: &Hold) {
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
    hold.wait();
    let _ = std::io::copy(&mut model, &mut stream);
}
