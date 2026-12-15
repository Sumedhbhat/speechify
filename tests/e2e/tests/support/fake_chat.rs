use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

pub struct Request {
    pub path: String,
    pub body: Value,
}

pub struct FakeChat {
    pub url: String,
    pub requests: Arc<Mutex<Vec<Request>>>,
}

impl FakeChat {
    pub fn answering(answer: impl Fn(&str) -> String + Send + 'static) -> FakeChat {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                serve(stream, &answer, &seen);
            }
        });
        FakeChat { url, requests }
    }

    pub fn chats(&self) -> Vec<Value> {
        let requests = self.requests.lock().unwrap();
        requests
            .iter()
            .filter(|request| request.path.ends_with("/chat") || request.path.ends_with("/completions"))
            .map(|request| request.body.clone())
            .collect()
    }
}

fn serve(stream: TcpStream, answer: &impl Fn(&str) -> String, seen: &Mutex<Vec<Request>>) {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let path = first.split_whitespace().nth(1).unwrap_or_default().to_string();
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        if line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let said = body["messages"][1]["content"].as_str().unwrap_or_default().to_string();
    let reply = if path.ends_with("/completions") {
        json!({"choices": [{"message": {"content": answer(&said)}}]})
    } else if path.ends_with("/api/chat") {
        json!({"message": {"content": answer(&said)}})
    } else {
        json!({})
    };
    seen.lock().unwrap().push(Request { path, body });
    let reply = reply.to_string();
    let mut stream = reader.into_inner();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(reply.as_bytes()).unwrap();
}
