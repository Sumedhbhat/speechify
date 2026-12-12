use super::{progress, seen};
use speechify_application::models::{pull_rewrite_model, rewrite_status};
use speechify_core::settings::Settings;
use speechify_core::testing::{Reply, Server};

const TAGS: &str = r#"{"models":[{"name":"qwen3:1.7b"}]}"#;

fn pointed_at(url: String) -> Settings {
    let mut settings = Settings::default();
    settings.rewrite.url = url;
    settings
}

#[test]
fn a_server_that_cannot_be_reached_has_no_models_and_cannot_pull() {
    let settings = pointed_at("http://127.0.0.1:9".into());
    let status = serde_json::to_value(rewrite_status(&settings)).unwrap();
    assert_eq!(status, serde_json::json!({"reachable": false, "models": []}));
    assert!(pull_rewrite_model(&settings, "qwen3:1.7b").is_err());
}

#[test]
fn a_reachable_server_lists_its_models() {
    let server = Server::start(vec![Reply::json(TAGS)]);
    let status = rewrite_status(&pointed_at(server.base()));
    assert!(status.reachable);
    assert_eq!(status.models, ["qwen3:1.7b"]);
}

#[test]
fn pulling_a_model_reports_progress_then_finishes() {
    let lines = "{\"completed\":1,\"total\":4}\n{\"completed\":2,\"total\":4}\n{\"status\":\"success\"}\n";
    let server = Server::start(vec![Reply::json(TAGS), Reply::json(lines)]);
    let mut updates = Vec::new();
    pull_rewrite_model(&pointed_at(server.base()), "gemma3:4b")
        .unwrap()
        .run(|update| updates.push(update));
    assert_eq!(
        seen(&updates),
        [
            progress("gemma3:4b", 1, 4, false, ""),
            progress("gemma3:4b", 0, 0, true, "")
        ]
    );
    assert!(String::from_utf8_lossy(&server.requests()[1].body).contains("gemma3:4b"));
}

#[test]
fn a_pull_the_server_refuses_finishes_with_its_error() {
    let server = Server::start(vec![Reply::json(TAGS), Reply::status(500, "no space")]);
    let mut updates = Vec::new();
    pull_rewrite_model(&pointed_at(server.base()), "gemma3:4b")
        .unwrap()
        .run(|update| updates.push(update));
    let last = seen(&updates).pop().unwrap();
    assert_eq!(last["finished"], true);
    assert_ne!(last["error"], "");
}
