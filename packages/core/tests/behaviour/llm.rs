use serde_json::{json, Value};
use speechify_core::context::{Category, Target};
use speechify_core::llm::*;
use speechify_core::settings::{Cleanup, NumberSystem, Spelling, Style};
use speechify_core::testing::{Reply, Server};
use speechify_core::trace::ModelTime;
use std::time::Duration;

fn chat(server: &Server, suffix: &str) -> Chat {
    Chat::new(
        &format!("{}{suffix}/", server.base()),
        "key",
        "gemma3:4b",
        Duration::from_secs(5),
    )
}

fn body(server: &Server, index: usize) -> Value {
    serde_json::from_slice(&server.requests()[index].body).unwrap()
}

#[test]
fn ollama_chat_disables_thinking_and_keeps_the_model_loaded() {
    let server = Server::start(vec![
        Reply::json(r#"{"message":{"content":"Hello."}}"#),
        Reply::json("{}"),
    ]);
    let chat = chat(&server, "");
    assert_eq!(chat.rewrite("sys", "user").unwrap(), "Hello.");
    assert_eq!(chat.model(), "gemma3:4b");
    let sent = body(&server, 0);
    assert!(server.requests()[0].head.starts_with("POST /api/chat "));
    assert_eq!(sent["think"], json!(false));
    assert_eq!(sent["keep_alive"], "30m");
    assert_eq!(sent["messages"][0]["content"], "sys");
    assert_eq!(sent["messages"][1]["content"], "user");
    assert_eq!(
        chat.rewrite("s", "u").unwrap_err(),
        "The language model sent an empty answer"
    );
}

#[test]
fn retries_without_the_thinking_switch_when_it_is_rejected() {
    let server = Server::start(vec![
        Reply::status(400, r#"{"error":"\"gemma3:4b\" does not support thinking"}"#),
        Reply::json(r#"{"message":{"content":"ok"}}"#),
        Reply::status(500, r#"{"error":"out of memory"}"#),
    ]);
    let chat = chat(&server, "");
    assert_eq!(chat.rewrite("s", "u").unwrap(), "ok");
    assert!(body(&server, 1).get("think").is_none());
    assert!(chat.rewrite("s", "u").unwrap_err().contains("out of memory"));
}

#[test]
fn openai_compatible_servers_retry_without_the_template_switch_when_it_is_rejected() {
    let server = Server::start(vec![
        Reply::status(
            400,
            r#"{"error":{"message":"Unrecognized request argument supplied: chat_template_kwargs"}}"#,
        ),
        Reply::json(r#"{"choices":[{"message":{"content":"ok"}}]}"#),
    ]);
    let chat = chat(&server, "/v1");
    assert_eq!(chat.rewrite("s", "u").unwrap(), "ok");
    assert!(body(&server, 0).get("chat_template_kwargs").is_some());
    assert!(body(&server, 1).get("chat_template_kwargs").is_none());
}

#[test]
fn ollama_reports_where_the_model_spent_its_time() {
    let server = Server::start(vec![Reply::json(
        r#"{"message":{"content":"Hi."},"load_duration":2500000,"prompt_eval_count":612,"prompt_eval_duration":1100000000,"eval_count":40,"eval_duration":300000000}"#,
    )]);
    let (text, time) = chat(&server, "").rewrite_timed("s", "u").unwrap();
    assert_eq!(text, "Hi.");
    assert_eq!(
        time,
        ModelTime {
            load_ms: Some(2),
            prompt_ms: Some(1100),
            answer_ms: Some(300),
            prompt_tokens: Some(612),
            answer_tokens: Some(40),
        }
    );
}

#[test]
fn openai_compatible_servers_report_tokens_only() {
    let server = Server::start(vec![Reply::json(
        r#"{"choices":[{"message":{"content":"Hi."}}],"usage":{"prompt_tokens":90,"completion_tokens":7}}"#,
    )]);
    let (_, time) = chat(&server, "/v1").rewrite_timed("s", "u").unwrap();
    assert_eq!(
        time,
        ModelTime {
            prompt_tokens: Some(90),
            answer_tokens: Some(7),
            ..ModelTime::default()
        }
    );
}

#[test]
fn openai_compatible_servers() {
    let server = Server::start(vec![
        Reply::json(r#"{"choices":[{"message":{"content":"Hi."}}]}"#),
        Reply::json(r#"{"choices":[]}"#),
        Reply::json(r#"{"data":[{"id":"a"},{"id":"b"}]}"#),
    ]);
    let chat = chat(&server, "/v1");
    assert_eq!(chat.rewrite("s", "u").unwrap(), "Hi.");
    assert!(server.requests()[0].head.starts_with("POST /v1/chat/completions "));
    let sent = body(&server, 0);
    assert_eq!(sent["chat_template_kwargs"], json!({"enable_thinking": false}));
    assert!(sent.get("think").is_none());
    assert!(chat.rewrite("s", "u").is_err());
    assert_eq!(chat.models().unwrap(), vec!["a", "b"]);
    chat.warm().unwrap();
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn ollama_models_warm_up_and_pull() {
    let server = Server::start(vec![
        Reply::json(r#"{"models":[{"name":"gemma3:4b"}]}"#),
        Reply::json("{}"),
        Reply::json("{}"),
        Reply::json("{\"status\":\"pulling\",\"completed\":5,\"total\":10}\n{\"status\":\"success\"}\n"),
        Reply::json("{\"error\":\"pull model manifest: file does not exist\"}\n"),
    ]);
    let chat = chat(&server, "");
    assert_eq!(chat.models().unwrap(), vec!["gemma3:4b"]);
    assert!(chat.models().unwrap().is_empty());
    chat.warm().unwrap();
    assert!(server.requests()[2].head.starts_with("POST /api/generate "));
    let mut seen = Vec::new();
    chat.pull(&mut |done, total| seen.push((done, total))).unwrap();
    assert_eq!(seen, vec![(5, 10), (0, 0)]);
    assert_eq!(
        chat.pull(&mut |_, _| {}).unwrap_err(),
        "pull model manifest: file does not exist"
    );
    assert!(chat.pull(&mut |_, _| {}).unwrap_err().starts_with("Could not reach"));
}

fn brief<'a>(target: &'a Target, vocabulary: &'a [String], examples: &'a [(String, String)]) -> Brief<'a> {
    Brief {
        level: Cleanup::Light,
        style: Style::Formal,
        category: Category::Other,
        spelling: Spelling::Indian,
        numbers: NumberSystem::Indian,
        target,
        vocabulary,
        examples,
        before: "",
    }
}

#[test]
fn cleanup_prompt_reflects_the_destination() {
    let target = Target {
        app: "Outlook".into(),
        process: String::new(),
        title: "Re: Budget".into(),
    };
    let vocabulary = vec!["Sumedh".to_string(), "kubectl".to_string()];
    let examples = vec![("um hi".to_string(), "Hi.".to_string())];
    let mut b = brief(&target, &vocabulary, &examples);
    b.category = Category::Email;
    let (system, user) = cleanup_prompt("hello there", &b);
    assert!(system.contains("numbered list"));
    assert!(system.contains("2,50,000") && system.contains("colour"));
    assert!(system.contains("Destination: Email. Tone: proper capitals"));
    assert!(system.contains("greeting and the sign-off"));
    assert!(system.contains("VOCABULARY (use these exact spellings when the speaker says them): Sumedh, kubectl"));
    assert!(system.contains("RAW: um hi\nRESULT: Hi."));
    assert!(system.contains("Do not add content and do not summarise"));
    assert_eq!(
        user,
        "CONTEXT: typing into Outlook, window \"Re: Budget\"\n\nRAW:\n<<<\nhello there\n>>>"
    );
}

#[test]
fn the_cleanup_prompt_is_an_intro_then_one_rule_per_line() {
    let target = Target::default();
    let (system, _) = cleanup_prompt("x", &brief(&target, &[], &[]));
    let mut lines = system.lines();
    assert!(!lines.next().unwrap().is_empty());
    let rest: Vec<&str> = lines.filter(|line| !line.trim().is_empty()).collect();
    assert_eq!(rest[0], "Rules:");
    assert!(rest[1..].iter().all(|line| line.starts_with("- ") && line.len() > 2));
    let own_words = |system: &str| system.matches("- Keep the speaker's own words").count();
    assert_eq!(own_words(&system), 1);
    let mut medium = brief(&target, &[], &[]);
    medium.level = Cleanup::Medium;
    let (tighter, _) = cleanup_prompt("x", &medium);
    assert_eq!(own_words(&tighter), 0);
    assert_eq!(
        tighter.matches("- Keep the speaker's meaning and every fact.").count(),
        1
    );
}

#[test]
fn cleanup_prompt_variants() {
    let target = Target::default();
    let mut b = brief(&target, &[], &[]);
    b.level = Cleanup::Medium;
    b.numbers = NumberSystem::International;
    b.spelling = Spelling::American;
    b.style = Style::VeryCasual;
    let (system, user) = cleanup_prompt("x", &b);
    assert!(system.contains("tighten wordy") && system.contains("250,000") && system.contains("texting a friend"));
    assert!(!system.contains("colour") && !system.contains("VOCABULARY (") && !system.contains("Examples"));
    assert_eq!(user, "RAW:\n<<<\nx\n>>>");
    b.category = Category::Terminal;
    let (system, _) = cleanup_prompt("x", &b);
    assert!(system.contains("--force") && !system.contains("Tone:"));
    for (style, word) in [(Style::Casual, "relaxed"), (Style::Excited, "upbeat")] {
        let mut b = brief(&target, &[], &[]);
        b.style = style;
        assert!(cleanup_prompt("x", &b).0.contains(word));
    }
    let app_only = Target {
        app: "Notes".into(),
        ..Target::default()
    };
    assert!(cleanup_prompt("x", &brief(&app_only, &[], &[]))
        .1
        .starts_with("CONTEXT: typing into Notes\n\n"));
}

#[test]
fn a_later_block_sees_the_end_of_what_came_before() {
    let target = Target::default();
    let mut b = brief(&target, &[], &[]);
    b.before = "We need two things:\n1. A budget";
    let (_, user) = cleanup_prompt("two a colour scheme", &b);
    assert_eq!(
            user,
            "EARLIER (already typed; context only, do not repeat it):\n<<<\nWe need two things:\n1. A budget\n>>>\n\nClean up only what follows. Continue a numbered list if RAW continues it.\n\nRAW:\n<<<\ntwo a colour scheme\n>>>"
        );
    let long = "word ".repeat(200);
    b.before = &long;
    let (_, user) = cleanup_prompt("x", &b);
    assert!(user.contains("<<<\n…") && user.len() < 600, "{user}");
}

#[test]
fn command_prompt_carries_selection_and_instruction() {
    let (system, user) = command_prompt("helo wrld", "fix the typos", &["Sumedh".to_string()]);
    assert!(system.contains("Known spellings: Sumedh"));
    assert_eq!(user, "INSTRUCTION: fix the typos\n\nTEXT:\n<<<\nhelo wrld\n>>>");
    assert!(!command_prompt("a", "b", &[]).0.contains("Known spellings"));
    assert_eq!(vet_command("```\nHello world\n```").as_deref(), Some("Hello world"));
    assert_eq!(vet_command("  "), None);
}

#[test]
fn accepts_faithful_cleanups() {
    assert_eq!(
        vet_cleanup("um so i think we should go", "I think we should go.").as_deref(),
        Some("I think we should go.")
    );
    assert_eq!(
        vet_cleanup("fine by me", "<think>hmm</think>\n\"Fine by me.\"").as_deref(),
        Some("Fine by me.")
    );
    assert_eq!(vet_cleanup("fine", "RESULT: “Fine.”").as_deref(), Some("Fine."));
    assert_eq!(vet_cleanup("fine", "<<<\nFine.\n>>>").as_deref(), Some("Fine."));
    assert_eq!(
        vet_cleanup("he said \"no\" and then \"yes\"", "He said \"no\" and then \"yes\"").as_deref(),
        Some("He said \"no\" and then \"yes\"")
    );
    assert_eq!(vet_cleanup("uh um", "EMPTY").as_deref(), Some(""));
    assert_eq!(
        vet_cleanup("sure i can do that tomorrow", "Sure, I can do that tomorrow.").as_deref(),
        Some("Sure, I can do that tomorrow.")
    );
    assert_eq!(
        vet_cleanup(
            "one buy milk two call mom three pay bills",
            "1. Buy milk\n2. Call mom\n3. Pay bills"
        )
        .as_deref(),
        Some("1. Buy milk\n2. Call mom\n3. Pay bills")
    );
}

#[test]
fn rejects_answers_instead_of_cleanups() {
    assert_eq!(vet_cleanup("let's meet at 2 actually 3 tomorrow", "2."), None);
    assert_eq!(vet_cleanup("what time is the standup tomorrow", "2."), None);
    assert_eq!(
        vet_cleanup(
            "what is the capital of france",
            "The capital of France is Paris, a city known for its culture."
        ),
        None
    );
    assert_eq!(
        vet_cleanup(
            "write an email to priya about the launch",
            "Sure! Here's a draft email to Priya about the launch:"
        ),
        None
    );
    assert_eq!(vet_cleanup("thanks", ""), None);
    assert_eq!(vet_cleanup("say hi", &"Hello there my friend. ".repeat(10)), None);
    assert_eq!(
        vet_cleanup(
            "tell the team the build passed",
            "Dear colleagues, kindly note compilation succeeded yesterday evening."
        ),
        None
    );
}

#[test]
fn a_block_may_carry_on_the_list_before_it() {
    let raw = "three pay the bills";
    assert_eq!(vet_cleanup(raw, "3. Pay the bills"), None);
    assert_eq!(
        vet_cleanup_after(raw, "3. Pay the bills", "My plan:\n1. Buy milk\n2. Call mom").as_deref(),
        Some("3. Pay the bills")
    );
    assert_eq!(vet_cleanup_after(raw, "3. Pay the bills", "We met."), None);
}

#[test]
fn invented_lists_are_rejected_even_when_the_words_overlap() {
    assert_eq!(
        vet_cleanup(
            "The summer programme begins tomorrow.",
            "1. Summer programme begins tomorrow."
        ),
        None
    );
    assert_eq!(
        vet_cleanup(
            "I stay in a warm place so during summer uh",
            "I stay in a warm place so during summer uh: 1. Warm Place."
        ),
        None
    );
    assert_eq!(
        vet_cleanup("The bullet train has two stops.", "- The bullet train has two stops."),
        None
    );
    assert_eq!(
        vet_cleanup("bullet rice bullet tea", "- Rice\n- Tea").as_deref(),
        Some("- Rice\n- Tea")
    );
    assert_eq!(
        vet_cleanup("1. Rice\n2. Tea", "1. Rice\n2. Tea").as_deref(),
        Some("1. Rice\n2. Tea")
    );
}

#[test]
fn scripted_rewriter_replays_answers() {
    let scripted = Scripted::new(vec![Ok("a".into()), Err("down".into())]);
    assert_eq!(scripted.rewrite("s", "u").unwrap(), "a");
    let chat = Chat::new("http://127.0.0.1:9", "", "gemma3:4b", Duration::from_secs(1));
    assert_eq!(chat.share().unwrap().model(), "gemma3:4b");
    assert_eq!(scripted.rewrite("s2", "u2").unwrap_err(), "down");
    assert_eq!(scripted.seen.borrow().len(), 2);
    assert_eq!(scripted.model(), "scripted");
}

#[test]
fn empty_sentinel_requires_a_source_without_meaningful_content() {
    for raw in ["send the final report to Priya tomorrow", "I", "123", "Meet (tomorrow)"] {
        assert_eq!(vet_cleanup(raw, "EMPTY"), None, "{raw}");
    }
    for raw in ["", "uh um", "[BLANK_AUDIO]", "uh, um..."] {
        assert_eq!(vet_cleanup(raw, "EMPTY").as_deref(), Some(""), "{raw}");
    }
}

#[test]
fn short_cleanup_answers_must_be_grounded() {
    assert_eq!(
        vet_cleanup("what is the capital of france please tell me", "Paris."),
        None
    );
    assert_eq!(vet_cleanup("Please bring files tomorrow", "Sushi awaits."), None);
    assert_eq!(
        vet_cleanup("um bring files tomorrow", "Bring files tomorrow.").as_deref(),
        Some("Bring files tomorrow.")
    );
}

#[test]
fn command_code_fences_drop_the_language_tag() {
    assert_eq!(
        vet_command("```python\nprint('hello')\n``` ").as_deref(),
        Some("print('hello')")
    );
    assert_eq!(
        vet_command("```rust\nfn main() {}\n```").as_deref(),
        Some("fn main() {}")
    );
    assert_eq!(vet_command("```hello```").as_deref(), Some("hello"));
    assert_eq!(vet_command("print('hello')").as_deref(), Some("print('hello')"));
}

#[test]
fn a_list_answer_is_kept_only_when_the_speaker_listed_items() {
    for (raw, list) in [
        (
            "First, check the invoice. Second, pay the supplier.",
            "1. Check the invoice.\n2. Pay the supplier.",
        ),
        ("bullet rice bullet tea", "- Rice\n- Tea"),
    ] {
        assert_eq!(vet_cleanup(raw, list).as_deref(), Some(list), "{raw}");
    }
    for (raw, list) in [
        (
            "I have one meeting and two calls today",
            "1. One meeting\n2. Two calls today",
        ),
        (
            "The second train arrives after the first",
            "1. The first\n2. The second train arrives",
        ),
        (
            "I have one dog and two cats and three birds",
            "1. One dog\n2. Two cats\n3. Three birds",
        ),
    ] {
        assert_eq!(vet_cleanup(raw, list), None, "{raw}");
    }
}
