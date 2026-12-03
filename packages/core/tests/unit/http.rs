use super::*;
use crate::testing::{temp_dir, Reply, Server};
use serde_json::json;

fn http() -> Http {
    Http::new(Some(Duration::from_secs(5)))
}

#[test]
fn json_requests_carry_the_key_and_body() {
    let server = Server::start(vec![
        Reply::json(r#"{"ok":true}"#),
        Reply::json(r#"{"n":1}"#),
        Reply::json("{}"),
    ]);
    assert_eq!(
        http().post_json(&server.url("/a"), "secret", &json!({"x": 1})).unwrap(),
        json!({"ok": true})
    );
    assert_eq!(http().get_json(&server.url("/b"), "").unwrap(), json!({"n": 1}));
    http()
        .post_bytes(&server.url("/c"), "k", "text/plain", b"hello")
        .unwrap();
    http().get_json(&server.url("/d"), "k2").unwrap_err();
    let requests = server.requests();
    assert!(requests[0].head.starts_with("POST /a "));
    assert!(requests[0].head.to_lowercase().contains("authorization: bearer secret"));
    assert_eq!(
        serde_json::from_slice::<Value>(&requests[0].body).unwrap(),
        json!({"x": 1})
    );
    assert!(requests[1].head.starts_with("GET /b ") && !requests[1].head.to_lowercase().contains("authorization"));
    assert!(requests[2].head.to_lowercase().contains("content-type: text/plain"));
    assert_eq!(requests[2].body, b"hello");
}

#[test]
fn errors_read_like_sentences() {
    let server = Server::start(vec![
        Reply::status(404, r#"{"error":"model 'x' not found"}"#),
        Reply::status(401, r#"{"error":{"message":"bad key"}}"#),
        Reply::status(500, "boom"),
        Reply::json("not json"),
    ]);
    let url = server.url("/v1");
    assert_eq!(
        http().get_json(&url, "").unwrap_err(),
        format!("{url} answered 404: model 'x' not found")
    );
    assert_eq!(
        http().get_json(&url, "").unwrap_err(),
        format!("{url} answered 401: bad key")
    );
    assert_eq!(
        http().post_json(&url, "", &json!({})).unwrap_err(),
        format!("{url} answered 500: boom")
    );
    assert_eq!(
        http().get_json(&url, "").unwrap_err(),
        format!("{url} did not answer with JSON")
    );
    let closed = server.url("/x");
    drop(server);
    assert!(http()
        .get_json(&closed, "")
        .unwrap_err()
        .starts_with("Could not reach 127.0.0.1:"));
    assert!(http()
        .get_json("http://name.invalid/x", "")
        .unwrap_err()
        .contains("name.invalid"));
    assert!(http()
        .get_json("nonsense", "")
        .unwrap_err()
        .starts_with("Request to nonsense failed"));
}

#[test]
fn slow_servers_time_out() {
    let server = Server::start(vec![Reply::json("{}").delayed(600)]);
    let quick = Http::new(Some(Duration::from_millis(100)));
    assert!(quick
        .get_json(&server.url("/slow"), "")
        .unwrap_err()
        .ends_with("took too long to answer"));
}

#[test]
fn streamed_lines() {
    let server = Server::start(vec![
        Reply::json("{\"status\":\"a\"}\nnoise\n{\"status\":\"b\"}\n"),
        Reply::json("{\"n\":1}\n{\"n\":2}\n"),
        Reply::status(500, "x"),
    ]);
    let mut seen = Vec::new();
    http()
        .post_lines(&server.url("/pull"), &json!({}), &mut |line| {
            seen.push(line["status"].as_str().unwrap().to_string());
            Ok(())
        })
        .unwrap();
    assert_eq!(seen, vec!["a", "b"]);
    assert_eq!(
        http()
            .post_lines(&server.url("/pull"), &json!({}), &mut |_| Err("stop".into()))
            .unwrap_err(),
        "stop"
    );
    assert!(http()
        .post_lines(&server.url("/pull"), &json!({}), &mut |_| Ok(()))
        .is_err());
}

#[test]
fn downloads_resume_and_cancel() {
    let dir = temp_dir("download");
    let dest = dir.join("model.gguf");
    let server = Server::start(vec![
        Reply::json("0123456789"),
        Reply::status(206, "56789"),
        Reply::json("whole"),
        Reply::json("abc").claiming(10),
        Reply::status(404, "gone"),
        Reply::json("late"),
    ]);
    // Cancelled part-way: the partial file stays for next time.
    assert_eq!(
        http()
            .download(&server.url("/m"), &dest, &mut |_, _| false)
            .unwrap_err(),
        "Download cancelled"
    );
    assert!(!dest.exists());
    std::fs::write(dest.with_extension("part"), "01234").unwrap();
    let mut last = (0, 0);
    http()
        .download(&server.url("/m"), &dest, &mut |done, total| {
            last = (done, total);
            true
        })
        .unwrap();
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "0123456789");
    assert_eq!(last, (10, 10));
    assert!(server.requests()[1].head.to_lowercase().contains("range: bytes=5-"));
    // A server without range support restarts from zero.
    std::fs::write(dest.with_extension("part"), "stale").unwrap();
    http().download(&server.url("/m"), &dest, &mut |_, _| true).unwrap();
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "whole");
    assert!(http()
        .download(&server.url("/m"), &dest, &mut |_, _| true)
        .unwrap_err()
        .contains("interrupted"));
    assert!(http()
        .download(&server.url("/m"), &dest, &mut |_, _| true)
        .unwrap_err()
        .contains("404"));
    std::fs::remove_file(dest.with_extension("part")).ok();
    assert!(http()
        .download(&server.url("/m"), &dir.join("no/such/file"), &mut |_, _| { true })
        .unwrap_err()
        .starts_with("Could not write"));
}

#[test]
fn stalled_download_body_times_out_and_keeps_the_partial_file() {
    use std::net::TcpListener;
    use std::sync::mpsc::channel;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/model", listener.local_addr().unwrap());
    let (release, wait) = channel::<()>();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 4096];
        assert!(stream.read(&mut request).unwrap() > 0);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc")
            .unwrap();
        wait.recv().unwrap();
    });
    let http = Http::with_timeouts(None, Some(Duration::from_millis(100)));
    let dest = temp_dir("stalled-download").join("model.gguf");
    let error = http.download(&url, &dest, &mut |_, _| true).unwrap_err();
    release.send(()).unwrap();
    server.join().unwrap();
    assert!(error.contains("interrupted"));
    assert!(!dest.exists());
    assert_eq!(std::fs::read(dest.with_extension("part")).unwrap(), b"abc");
}
