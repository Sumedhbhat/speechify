#[path = "../support/fake_chat.rs"]
mod fake_chat;

use fake_chat::FakeChat;
use speechify_core::{Chat, Cleaned, Term, TextPipeline};
use std::time::{Duration, Instant};

fn priya() -> Vec<Term> {
    vec![Term {
        written: "Priya".into(),
        heard: vec!["pria".into()],
    }]
}

fn polished(fake: &FakeChat, cleanup: bool, text: &str) -> Cleaned {
    TextPipeline::for_dictation(cleanup, &priya(), Some(Chat::new(&fake.url, "test-model"))).apply(text)
}

#[test]
fn the_model_polishes_the_cleaned_text_and_is_told_your_words() {
    let fake = FakeChat::answering(|_| "Send it to Priya on Friday.".into());
    let cleaned = polished(&fake, true, "um send it to pria on friday");
    assert_eq!(cleaned.text, "Send it to Priya on Friday.");
    assert!(cleaned.problems.is_empty(), "{:?}", cleaned.problems);
    let chats = fake.chats();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0]["model"], "test-model");
    assert_eq!(chats[0]["messages"][1]["content"], "Send it to Priya on friday");
    let system = chats[0]["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("Vocabulary (spell these exactly): Priya"), "{system}");
}

#[test]
fn an_answer_instead_of_a_cleanup_is_not_pasted() {
    let answers = [
        "Sure! Here is an email to Priya about Friday.",
        "1. Send it to Priya\n2. On Friday",
        "Dear team, I wanted to let you know that the quarterly report is ready for your review today.",
    ];
    for answer in answers {
        let fake = FakeChat::answering(move |_| answer.to_string());
        let cleaned = polished(&fake, true, "send it to pria on friday");
        assert_eq!(cleaned.text, "Send it to Priya on friday", "for {answer:?}");
        assert_eq!(cleaned.problems.len(), 1, "for {answer:?}");
    }
}

#[test]
fn a_model_that_cannot_be_reached_leaves_the_rule_cleaned_text() {
    let started = Instant::now();
    let chat = Chat::new("http://127.0.0.1:9", "test-model");
    let cleaned = TextPipeline::for_dictation(true, &priya(), Some(chat)).apply("um send it to pria");
    assert_eq!(cleaned.text, "Send it to Priya");
    assert_eq!(cleaned.problems.len(), 1);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn only_filler_becomes_nothing_and_openai_style_servers_work() {
    let ollama = FakeChat::answering(|_| "EMPTY".into());
    assert_eq!(polished(&ollama, false, "um, uh.").text, "");
    let openai = FakeChat::answering(|said| format!("“{}.”", said.replace("pria", "Priya")));
    let url = format!("{}/v1", openai.url);
    let cleaned = TextPipeline::for_dictation(false, &[], Some(Chat::new(&url, "test-model"))).apply("ask pria");
    assert_eq!(cleaned.text, "ask Priya.");
    let requests = openai.requests.lock().unwrap();
    assert_eq!(requests[0].path, "/v1/chat/completions");
}
