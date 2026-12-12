use crate::fakes::{library, save};
use speechify_application::library::Rule;
use speechify_core::context::Category;
use speechify_core::testing::{Reply, Server};

#[test]
fn a_preview_formats_with_the_users_settings() {
    let library = library("preview");
    save(&library, |settings| settings.rewrite.enabled = false);
    assert_eq!(library.try_format("um hello there", "Slack"), "Hello there");
    assert_eq!(library.try_format("", "Slack"), "");
}

#[test]
fn a_preview_follows_the_users_rules_for_the_app() {
    let library = library("preview-rules");
    save(&library, |settings| settings.rewrite.enabled = false);
    library
        .save_rules(&[Rule {
            pattern: "myterm".into(),
            category: Category::Terminal,
        }])
        .unwrap();
    assert_eq!(library.try_format("um git status", "MyTerm"), "um git status");
}

#[test]
fn a_preview_asks_the_language_model_when_cleanup_is_on() {
    let server = Server::start(vec![Reply::json(
        r#"{"choices":[{"message":{"content":"Hello there, friend."}}]}"#,
    )]);
    let library = library("preview-model");
    save(&library, |settings| {
        settings.rewrite.enabled = true;
        settings.rewrite.url = server.base();
    });
    let shown = library.try_format(
        "so um the plan for the launch is that we finish the review on monday and ship it on thursday",
        "Slack",
    );
    assert!(!shown.is_empty());
    assert_eq!(server.requests().len(), 1);
}

#[cfg(not(windows))]
#[test]
fn without_a_database_there_is_no_preview() {
    let library = library("preview-gone");
    std::fs::remove_dir_all(library.data_dir()).unwrap();
    assert_eq!(library.try_format("hello", "Slack"), "");
}
