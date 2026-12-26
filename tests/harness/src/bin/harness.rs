use serde::Deserialize;
use serde_json::{Value, json};
use speechify_harness::{Backend, Clip, Seed};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Deserialize)]
struct Invoke {
    cmd: String,
    #[serde(default)]
    args: Value,
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let dir = PathBuf::from(arguments.next().expect("usage: harness <folder> [seed.json]"));
    let seed: Seed = match arguments.next() {
        Some(seed) => serde_json::from_str(&seed).expect("the seed is valid JSON"),
        None => Seed::default(),
    };
    Backend::serve(&seed, &dir, |backend| {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let token = Arc::new(format!("{:016x}", RandomState::new().build_hasher().finish()));
        println!("http://{}/{token}", listener.local_addr().expect("a bound port"));
        for stream in listener.incoming().flatten() {
            let (backend, token) = (Arc::clone(&backend), Arc::clone(&token));
            std::thread::spawn(move || serve(&backend, &token, stream));
        }
    })
    .expect("the backend starts");
}

fn serve(backend: &Backend, token: &str, mut stream: TcpStream) {
    let Some(request) = speechify_harness::http::read(&stream) else {
        return;
    };
    let path: Vec<&str> = request.path.trim_matches('/').split('/').collect();
    let Some((_, path)) = path.split_first().filter(|(first, _)| **first == token) else {
        return speechify_harness::http::respond(&mut stream, 404, "null");
    };
    let reply = match (request.method.as_str(), path) {
        ("GET", ["events"]) => return stream_events(backend, stream),
        ("POST", ["ipc", label]) => invoke(backend, label, &request.body),
        ("POST", ["press"]) => {
            backend.press();
            Ok(Value::Null)
        }
        ("POST", ["release"]) => {
            backend.release();
            Ok(Value::Null)
        }
        ("POST", ["speak", clip]) => match Clip::named(clip) {
            Some(clip) => backend
                .speak(&clip)
                .map(|()| Value::Null)
                .map_err(|error| json!(error.to_string())),
            None => Err(json!(format!("there is no clip {clip}"))),
        },
        ("POST", ["unplug"]) => {
            backend.unplug_microphone();
            Ok(Value::Null)
        }
        ("POST", ["answer"]) => {
            backend.let_the_model_answer();
            Ok(Value::Null)
        }
        ("POST", ["download"]) => {
            backend.finish_download();
            Ok(Value::Null)
        }
        ("GET", ["pasted"]) => Ok(json!(backend.pasted())),
        ("GET", ["chats"]) => Ok(json!(backend.chats())),
        ("GET", ["releases"]) => Ok(json!(backend.release_pages())),
        ("GET", ["installs"]) => Ok(json!(backend.installs())),
        ("GET", ["saved", file]) => Ok(json!(backend.saved(file))),
        ("POST", ["quit"]) => {
            speechify_harness::http::respond(&mut stream, 200, "null");
            std::process::exit(0);
        }
        _ => Err(json!(format!(
            "{} {} is not a harness route",
            request.method, request.path
        ))),
    };
    match reply {
        Ok(body) => speechify_harness::http::respond(&mut stream, 200, &body.to_string()),
        Err(body) => speechify_harness::http::respond(&mut stream, 400, &body.to_string()),
    }
}

fn invoke(backend: &Backend, label: &str, body: &[u8]) -> Result<Value, Value> {
    let invoke: Invoke = serde_json::from_slice(body).map_err(|error| json!(error.to_string()))?;
    backend.invoke(label, &invoke.cmd, invoke.args)
}

fn stream_events(backend: &Backend, mut stream: TcpStream) {
    let events = backend.events();
    if speechify_harness::http::head(&mut stream, 200, "text/event-stream", None).is_err() {
        return;
    }
    for event in events {
        if write!(stream, "data: {event}\n\n")
            .and_then(|()| stream.flush())
            .is_err()
        {
            return;
        }
    }
}
