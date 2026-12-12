use crate::library::tests::{library, with_missing_data_dir};

#[test]
fn formats_with_the_users_settings() {
    let library = library("preview");
    let mut settings = library.settings();
    settings.rewrite.enabled = false;
    library.save_settings(&settings, |_| Ok(())).unwrap();
    assert_eq!(library.try_format("um hello there", "Slack"), "Hello there");
    assert_eq!(library.try_format("", "Slack"), "");

    let library = with_missing_data_dir(library);
    assert_eq!(library.try_format("hello", "Slack"), "", "no database, no preview");
}

#[test]
fn the_preview_lets_the_model_think_when_the_user_turned_thinking_on() {
    use speechify_core::testing::{Reply, Server};
    let server = Server::start(vec![Reply::json(
        r#"{"message":{"content":"Buy milk, eggs and bread."},"done_reason":"stop"}"#,
    )]);
    let library = library("preview-thinking");
    let mut settings = library.settings();
    settings.rewrite.url = server.base();
    settings.rewrite.model = "qwen3:0.6b".into();
    settings.rewrite.thinking = true;
    settings.rewrite.min_words = 0;
    library.save_settings(&settings, |_| Ok(())).unwrap();
    assert_eq!(
        library.try_format("um buy milk eggs and bread", "Slack"),
        "Buy milk, eggs and bread."
    );
    let sent: serde_json::Value = serde_json::from_slice(&server.requests()[0].body).unwrap();
    assert_eq!(sent["think"], true);
    assert_eq!(sent["options"]["num_predict"], 64);
}
