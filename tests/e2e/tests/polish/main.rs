#[path = "../support/fake_chat.rs"]
mod fake_chat;

use fake_chat::FakeChat;
use serde_json::json;
use speechify_core::{Chat, Cleaned, Term, TextPipeline};
use std::time::{Duration, Instant};

fn term(written: &str, heard: &[&str]) -> Term {
    Term {
        written: written.into(),
        heard: heard.iter().map(|form| (*form).into()).collect(),
    }
}

fn through(chat: Chat, cleanup: bool, terms: &[Term], text: &str) -> Cleaned {
    TextPipeline::for_dictation(cleanup, terms, Some(Box::new(chat))).apply(text)
}

fn polished(url: &str, text: &str) -> Cleaned {
    through(Chat::new(url, "test-model"), false, &[], text)
}

fn answered(answer: &'static str, text: &str) -> Cleaned {
    polished(&FakeChat::answering(move |_| answer.to_string()).url, text)
}

#[test]
fn the_model_polishes_the_cleaned_text_and_is_told_your_words() {
    let fake = FakeChat::answering(|_| "Send it to Priya on Friday.".into());
    let terms = [term("Priya", &["pria"])];
    let cleaned = through(
        Chat::new(&fake.url, "test-model"),
        true,
        &terms,
        "um send it to pria on friday",
    );
    assert_eq!(cleaned.text, "Send it to Priya on Friday.");
    assert!(cleaned.problems.is_empty(), "{:?}", cleaned.problems);
    let chats = fake.chats();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0]["model"], "test-model");
    assert_eq!(
        chats[0]["messages"][1]["content"],
        "<transcript>\nSend it to Priya on friday\n</transcript>"
    );
    let system = chats[0]["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("Vocabulary (spell these exactly): Priya"), "{system}");
}

#[test]
fn ordinary_cleanups_are_accepted() {
    let cases = [
        ("At 2, actually 3.", "At 3."),
        ("Sure, I can do that tomorrow.", "Sure, I can do that tomorrow."),
        ("I'm sorry I missed your call.", "I'm sorry I missed your call."),
        (
            "Buy first milk second eggs third bread",
            "Buy:\n1. Milk\n2. Eggs\n3. Bread",
        ),
        (
            "send the deck comma then call me",
            "Cleaned text: Send the deck, then call me.",
        ),
        ("Okay.", "</think>Okay."),
        ("Meet at 2, no, make that 3.", "Meet at 3."),
        ("Buy five apples.", "Buy 5 apples."),
        ("Don't forget the milk.", "Do not forget the milk."),
        ("I am ready.", "I'm ready."),
        ("Hi comma new line thanks", "Hi,\nThanks."),
    ];
    for (said, answer) in cases {
        let cleaned = answered(answer, said);
        assert!(
            cleaned.problems.is_empty(),
            "{said:?} -> {answer:?}: {:?}",
            cleaned.problems
        );
    }
    assert_eq!(
        answered(
            "Cleaned text: Send the deck, then call me.",
            "send the deck comma then call me"
        )
        .text,
        "Send the deck, then call me."
    );
}

#[test]
fn answers_that_change_what_was_said_are_not_pasted() {
    let cases = [
        ("Do not approve the transfer.", "Approve the transfer."),
        ("Pay Sam $50.", "Pay Sam $500."),
        ("Call Alex at five.", "Call Sarah at five."),
        ("What is the capital of France?", "The capital of France is Paris."),
        (
            "How do I reset my password on the portal?",
            "To reset your password on the portal, go to settings and click reset password.",
        ),
        (
            "Please send the meeting notes to Priya and remind her about Friday.",
            "Please send",
        ),
        (
            "Dear Priya, thanks for the update on the launch.",
            "Dear Priya, thanks for the update on the launch. I look forward to hearing more about the timeline.",
        ),
        (
            "send it to Priya on Friday",
            "Sure! Here is an email to Priya about Friday.",
        ),
        ("milk and eggs", "1. Milk\n2. Eggs"),
        ("Mm hmm.", "EMPTY"),
        ("I wouldn't approve the transfer.", "I would approve the transfer."),
        ("I paid $1.50.", "I paid $50."),
        ("Set it to -5 degrees.", "Set it to 5 degrees."),
        ("Send $50 to Sam and $500 to Alex.", "Send $500 to Sam and $50 to Alex."),
        ("Please cancel my appointment.", "Please."),
        ("Remind me to read.", "..."),
        (
            "What time is the meeting?",
            "What time is the meeting? The meeting is at noon.",
        ),
    ];
    for (said, answer) in cases {
        let cleaned = answered(answer, said);
        assert_eq!(cleaned.text, said, "{answer:?} was pasted");
        assert_eq!(cleaned.problems.len(), 1, "{said:?} -> {answer:?}");
    }
}

#[test]
fn odd_or_cut_short_replies_fall_back_without_crashing() {
    let replies = [
        json!({"choices": []}),
        json!({"error": "Oops"}),
        json!({"message": "str"}),
        json!({"message": {"content": "Send it", "role": "assistant"}, "done_reason": "length"}),
    ];
    for reply in replies {
        let fake = FakeChat::replying(reply.clone());
        let cleaned = polished(&fake.url, "send it to Priya");
        assert_eq!(cleaned.text, "send it to Priya", "{reply}");
        assert_eq!(cleaned.problems.len(), 1, "{reply}");
    }
}

#[test]
fn a_slow_or_missing_model_falls_back_and_says_where_it_looked() {
    let stalled = FakeChat::stalling(Duration::from_secs(5));
    let started = Instant::now();
    let chat = Chat::with_timeout(&stalled.url, "test-model", Duration::from_millis(500));
    let cleaned = through(chat, false, &[], "send it to Priya");
    assert_eq!(cleaned.text, "send it to Priya");
    assert!(started.elapsed() < Duration::from_secs(3));
    let missing = polished("http://127.0.0.1:9", "send it to Priya");
    assert!(
        missing.problems[0].contains("couldn't reach the language model at http://127.0.0.1:9"),
        "{:?}",
        missing.problems
    );
    let remote = polished("http://192.0.2.1:11434", "send it to Priya");
    assert!(remote.problems[0].contains("https"), "{:?}", remote.problems);
    let secret = polished("https://user:CANARY@localhost/v1", "send it to Priya");
    assert!(
        secret.problems[0].contains("user name or password"),
        "{:?}",
        secret.problems
    );
    assert!(!secret.problems[0].contains("CANARY"), "{:?}", secret.problems);
}

#[test]
fn your_spellings_survive_the_model_and_openai_style_servers_work() {
    let fake = FakeChat::answering(|said| format!("“{}.”", said.replacen("kubectl", "Kubectl", 1)));
    let url = format!("{}/v1", fake.url);
    let terms = [term("kubectl", &[])];
    let cleaned = through(Chat::new(&url, "test-model"), false, &terms, "kubectl get pods");
    assert_eq!(cleaned.text, "kubectl get pods.");
    assert_eq!(fake.requests.lock().unwrap()[0].path, "/v1/chat/completions");
    assert_eq!(answered("EMPTY.", "um, uh.").text, "");
}

#[test]
fn what_the_speaker_said_is_kept_as_said() {
    let terms = [term("US", &[]), term("Will", &[])];
    let echo = FakeChat::answering(str::to_string);
    let chat = || Chat::new(&echo.url, "test-model");
    assert_eq!(
        through(chat(), false, &terms, "The US told us Will will call.").text,
        "The US told us Will will call."
    );
    assert_eq!(
        answered("Result: the build passed.", "Result: the build passed.").text,
        "Result: the build passed."
    );
    assert_eq!(answered("\"Ship it.\"", "\"Ship it.\"").text, "\"Ship it.\"");
}
