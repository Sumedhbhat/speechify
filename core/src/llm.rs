//! Language-model cleanup: prompts, the client, and checks on what comes back.

use crate::context::{Category, Target};
use crate::diff::normalize;
use crate::http::Http;
use crate::settings::{Cleanup, NumberSystem, Spelling, Style};
use crate::trace::ModelTime;
use crate::Result;
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::Duration;

/// Anything that can rewrite text given instructions.
pub trait Rewriter {
    fn rewrite(&self, system: &str, user: &str) -> Result<String>;
    fn rewrite_timed(&self, system: &str, user: &str) -> Result<(String, ModelTime)> {
        self.rewrite(system, user).map(|text| (text, ModelTime::default()))
    }
    fn model(&self) -> &str;
    /// Another handle on this model, for a thread of its own, if it can be
    /// used from one. `None` means it works only where it is.
    fn share(&self) -> Option<Box<dyn Rewriter + Send>> {
        None
    }
}

/// A chat model behind Ollama or any OpenAI-compatible server.
#[derive(Clone)]
pub struct Chat {
    http: Http,
    url: String,
    key: String,
    model: String,
}

impl Chat {
    pub fn new(url: &str, key: &str, model: &str, timeout: Duration) -> Chat {
        Chat {
            http: Http::new(Some(timeout)),
            url: url.trim().trim_end_matches('/').to_string(),
            key: key.into(),
            model: model.into(),
        }
    }

    /// A base URL ending in /v1 speaks the OpenAI API; anything else is Ollama.
    fn openai(&self) -> bool {
        self.url.ends_with("/v1")
    }

    /// Model names the server has available.
    pub fn models(&self) -> Result<Vec<String>> {
        let (path, list, field) =
            if self.openai() { ("/models", "data", "id") } else { ("/api/tags", "models", "name") };
        let answer = self.http.get_json(&format!("{}{path}", self.url), &self.key)?;
        let names = answer[list].as_array().map(|items| {
            items
                .iter()
                .filter_map(|item| item[field].as_str().map(str::to_string))
                .collect()
        });
        Ok(names.unwrap_or_default())
    }

    /// Loads the model into memory so the first dictation is not slow.
    /// Only Ollama needs this; other servers keep their model loaded.
    pub fn warm(&self) -> Result<()> {
        if self.openai() {
            return Ok(());
        }
        self.http
            .post_json(
                &format!("{}/api/generate", self.url),
                &self.key,
                &json!({"model": self.model, "keep_alive": "30m"}),
            )
            .map(|_| ())
    }

    /// Downloads the model through Ollama, reporting (done, total) bytes.
    pub fn pull(&self, progress: &mut dyn FnMut(u64, u64)) -> Result<()> {
        let mut failure = None;
        Http::new(None).post_lines(
            &format!("{}/api/pull", self.url),
            &json!({"model": self.model}),
            &mut |line| {
                if let Some(error) = line["error"].as_str() {
                    failure = Some(error.to_string());
                }
                progress(
                    line["completed"].as_u64().unwrap_or(0),
                    line["total"].as_u64().unwrap_or(0),
                );
                Ok(())
            },
        )?;
        failure.map_or(Ok(()), Err)
    }

    fn ask(&self, system: &str, user: &str, think_off: bool) -> Result<(String, ModelTime)> {
        let messages = json!([{"role": "system", "content": system}, {"role": "user", "content": user}]);
        if self.openai() {
            let mut body = json!({"model": self.model, "messages": messages, "temperature": 0, "stream": false});
            if think_off {
                // OpenAI-compatible servers hand these to the chat template; Qwen3's
                // reads enable_thinking, and templates without it ignore it.
                body["chat_template_kwargs"] = json!({"enable_thinking": false});
            }
            let answer = self
                .http
                .post_json(&format!("{}/chat/completions", self.url), &self.key, &body)?;
            let time = ModelTime {
                prompt_tokens: count(&answer["usage"]["prompt_tokens"]),
                answer_tokens: count(&answer["usage"]["completion_tokens"]),
                ..ModelTime::default()
            };
            return answer["choices"][0]["message"]["content"]
                .as_str()
                .map(|text| (text.to_string(), time))
                .ok_or_else(|| "The language model sent an empty answer".to_string());
        }
        let mut body = json!({"model": self.model, "messages": messages, "stream": false, "keep_alive": "30m", "options": {"temperature": 0}});
        if think_off {
            body["think"] = json!(false);
        }
        let answer = self
            .http
            .post_json(&format!("{}/api/chat", self.url), &self.key, &body)?;
        let time = ModelTime {
            load_ms: nanos_to_ms(&answer["load_duration"]),
            prompt_ms: nanos_to_ms(&answer["prompt_eval_duration"]),
            answer_ms: nanos_to_ms(&answer["eval_duration"]),
            prompt_tokens: count(&answer["prompt_eval_count"]),
            answer_tokens: count(&answer["eval_count"]),
        };
        answer["message"]["content"]
            .as_str()
            .map(|text| (text.to_string(), time))
            .ok_or_else(|| "The language model sent an empty answer".to_string())
    }
}

fn count(value: &Value) -> Option<u32> {
    value.as_u64().map(|n| n.min(u32::MAX as u64) as u32)
}

fn nanos_to_ms(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .map(|nanos| (nanos / 1_000_000).min(u32::MAX as u64) as u32)
}

impl Rewriter for Chat {
    fn rewrite(&self, system: &str, user: &str) -> Result<String> {
        self.rewrite_timed(system, user).map(|(text, _)| text)
    }

    fn rewrite_timed(&self, system: &str, user: &str) -> Result<(String, ModelTime)> {
        // Reasoning models think by default, which is slow and unwanted here.
        // Models without a thinking mode, and servers that do not know the
        // template switch, reject it, so retry without it.
        match self.ask(system, user, true) {
            Err(error) if error.contains("think") || error.contains("chat_template_kwargs") => {
                self.ask(system, user, false)
            }
            other => other,
        }
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn share(&self) -> Option<Box<dyn Rewriter + Send>> {
        Some(Box::new(self.clone()))
    }
}

/// Everything the cleanup prompt depends on.
pub struct Brief<'a> {
    pub level: Cleanup,
    pub style: Style,
    pub category: Category,
    pub spelling: Spelling,
    pub numbers: NumberSystem,
    pub target: &'a Target,
    /// Known spellings: names, products, jargon.
    pub vocabulary: &'a [String],
    /// Worked examples from the nightly teacher: (heard, ideal).
    pub examples: &'a [(String, String)],
    /// The cleaned-up text that comes before RAW in the same dictation,
    /// when a long one is cleaned up in blocks while it is being spoken.
    pub before: &'a str,
}

/// How much of the earlier text a block's prompt carries.
const BEFORE_CHARS: usize = 400;

const CLEANUP: &str = include_str!("prompts/cleanup.txt");

/// Returns (system, user) messages asking a model to clean `raw`.
pub fn cleanup_prompt(raw: &str, brief: &Brief) -> (String, String) {
    let intro = CLEANUP.lines().next().unwrap_or_default().trim_end();
    let mut rules: Vec<String> = CLEANUP
        .lines()
        .filter_map(|line| line.trim_end().strip_prefix("- "))
        .map(str::to_string)
        .collect();
    if brief.level == Cleanup::Medium {
        for rule in rules
            .iter_mut()
            .filter(|rule| rule.starts_with("Keep the speaker's own words"))
        {
            *rule = "Keep the speaker's meaning and every fact. You may tighten wordy or repetitive phrasing, but do not add content.".into();
        }
    }
    rules.push(match brief.numbers {
        NumberSystem::Indian => "Write numbers as digits where natural, the Indian way: lakh and crore, ₹ for rupees, and grouping such as 2,50,000.".into(),
        NumberSystem::International => "Write numbers as digits where natural, grouped in thousands such as 250,000.".into(),
    });
    if brief.category.literal() {
        rules.push("This goes into a code editor or terminal. Keep commands, flags, paths and identifiers exactly: \"dash dash force\" is \"--force\", \"underscore\" is \"_\". Do not change spelling or add a closing full stop to commands.".into());
    } else {
        if brief.spelling == Spelling::Indian {
            rules.push("Use Indian English spelling (colour, organise, centre) and keep Indian English words and names as spoken.".into());
        }
        let tone = match brief.style {
            Style::Formal => "proper capitals and full punctuation",
            Style::Casual => "relaxed; capitals, light punctuation",
            Style::VeryCasual => "very casual, like texting a friend; light punctuation",
            Style::Excited => "upbeat and warm",
        };
        rules.push(format!("Destination: {}. Tone: {tone}.", brief.category.label()));
        if brief.category == Category::Email {
            rules.push(
                "For an email, put the greeting and the sign-off on their own lines, only if the speaker said them."
                    .into(),
            );
        }
    }
    let mut system = format!("{intro}\n\nRules:\n");
    for rule in &rules {
        system.push_str(&format!("- {rule}\n"));
    }
    if !brief.vocabulary.is_empty() {
        let terms: Vec<&str> = brief.vocabulary.iter().take(150).map(String::as_str).collect();
        system.push_str(&format!(
            "\nVOCABULARY (use these exact spellings when the speaker says them): {}\n",
            terms.join(", ")
        ));
    }
    if !brief.examples.is_empty() {
        system.push_str("\nExamples of this user's dictations and the ideal result:\n");
        for (heard, ideal) in brief.examples {
            system.push_str(&format!("RAW: {heard}\nRESULT: {ideal}\n\n"));
        }
    }
    let mut user = String::new();
    if !brief.target.app.is_empty() {
        user.push_str(&format!("CONTEXT: typing into {}", brief.target.app));
        if !brief.target.title.is_empty() {
            let title: String = brief.target.title.chars().take(120).collect();
            user.push_str(&format!(", window \"{title}\""));
        }
        user.push_str("\n\n");
    }
    let before = brief.before.trim();
    if !before.is_empty() {
        let skip = before.chars().count().saturating_sub(BEFORE_CHARS);
        let tail: String = before.chars().skip(skip).collect();
        let ellipsis = if skip > 0 { "…" } else { "" };
        user.push_str(&format!(
            "EARLIER (already typed; context only, do not repeat it):\n<<<\n{ellipsis}{tail}\n>>>\n\nClean up only what follows. Continue a numbered list if RAW continues it.\n\n"
        ));
    }
    user.push_str(&format!("RAW:\n<<<\n{raw}\n>>>"));
    (system.trim_end().to_string(), user)
}

/// Returns (system, user) messages for Command Mode: rewrite `selected`
/// as the spoken `instruction` says.
pub fn command_prompt(selected: &str, instruction: &str, vocabulary: &[String]) -> (String, String) {
    let mut system = String::from(
        "You edit text by voice command. Apply INSTRUCTION to TEXT and return only the replacement text: no preface, no quotes, no explanation, no markdown fences. Keep the language and anything the instruction does not ask you to change. If TEXT is empty, write what INSTRUCTION asks for.",
    );
    if !vocabulary.is_empty() {
        system.push_str(&format!("\nKnown spellings: {}", vocabulary.join(", ")));
    }
    (
        system,
        format!("INSTRUCTION: {instruction}\n\nTEXT:\n<<<\n{selected}\n>>>"),
    )
}

static THINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<think>.*?</think>").unwrap());
static PREAMBLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(sure|certainly|of course|absolutely|here(?:'s| is| are)|i'd be happy|i would be happy|i can help|i'm sorry|i am sorry|i cannot|i can't|as an ai|okay, here)\b").unwrap()
});

static LIST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)(?:^|:\s+)\s*(?:[-*•]|[0-9]+[.)])\s+").unwrap());

fn content_words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(normalize)
        .filter(|word| word.chars().count() > 2 && word.chars().all(char::is_alphabetic))
        .collect()
}

/// Strips wrappers a model adds around its answer.
fn unwrap_answer(output: &str) -> String {
    let mut text = THINK.replace_all(output, "").trim().to_string();
    if text.starts_with("```") {
        text = match text.strip_prefix("```").unwrap().split_once('\n') {
            Some((_, body)) => body.trim_end().trim_end_matches("```").trim().to_string(),
            None => text.trim_matches('`').trim().to_string(),
        };
    }
    for label in ["RESULT:", "OUTPUT:", "<<<"] {
        if let Some(rest) = text.strip_prefix(label) {
            text = rest.trim().to_string();
        }
    }
    text = text.trim_end_matches(">>>").trim().to_string();
    let quoted = text.len() >= 2
        && ((text.starts_with('"') && text.ends_with('"')) || (text.starts_with('“') && text.ends_with('”')));
    if quoted && text.matches(['"', '“', '”']).count() == 2 {
        let mut chars = text.chars();
        chars.next();
        chars.next_back();
        text = chars.as_str().trim().to_string();
    }
    text
}

/// Vets a cleanup answer against what was heard. `None` means the model
/// went off the rails (answered the question, invented text) and the
/// rule-based result should be used instead. `Some("")` means "nothing said".
pub fn vet_cleanup(raw: &str, output: &str) -> Option<String> {
    vet_cleanup_after(raw, output, "")
}

/// Like `vet_cleanup`, for a block that `before` precedes: a block may
/// carry on a numbered list that `before` ends in.
pub fn vet_cleanup_after(raw: &str, output: &str, before: &str) -> Option<String> {
    let continues_list = before.lines().last().is_some_and(|line| LIST.is_match(line));
    let text = unwrap_answer(output);
    if text == "EMPTY" {
        let source = crate::format::remove_fillers(
            &crate::pipeline::transcribe::strip_tags(raw),
            &mut crate::format::Edits::default(),
        );
        return (!source.chars().any(char::is_alphanumeric)).then(String::new);
    }
    if text.is_empty() {
        return None;
    }
    if PREAMBLE.is_match(&text) && !PREAMBLE.is_match(raw.trim()) {
        return None;
    }
    if LIST.is_match(&text) && !continues_list && !LIST.is_match(raw) && !crate::format::enumerated(raw) {
        return None;
    }
    let (heard, written) = (content_words(raw), content_words(&text));
    // A cleanup never grows the text much, and almost all its words were spoken.
    if text.split_whitespace().count() > raw.split_whitespace().count() * 3 / 2 + 8 {
        return None;
    }
    let kept = written.iter().filter(|word| heard.contains(word)).count();
    // An answer with no words at all ("2.") is not a cleanup of speech that had some.
    if (written.is_empty() && !heard.is_empty()) || (kept as f64) < written.len() as f64 * 0.5 {
        return None;
    }
    Some(text)
}

/// Vets a Command Mode answer: only wrappers are removed.
pub fn vet_command(output: &str) -> Option<String> {
    Some(unwrap_answer(output)).filter(|text| !text.is_empty())
}

#[cfg(any(test, feature = "fakes"))]
pub struct Scripted {
    pub answers: std::cell::RefCell<Vec<Result<String>>>,
    pub seen: std::cell::RefCell<Vec<(String, String)>>,
}

#[cfg(any(test, feature = "fakes"))]
impl Scripted {
    pub fn new(answers: Vec<Result<String>>) -> Scripted {
        Scripted {
            answers: answers.into(),
            seen: vec![].into(),
        }
    }
}

#[cfg(any(test, feature = "fakes"))]
impl Rewriter for Scripted {
    fn rewrite(&self, system: &str, user: &str) -> Result<String> {
        self.seen.borrow_mut().push((system.into(), user.into()));
        self.answers.borrow_mut().remove(0)
    }

    fn model(&self) -> &str {
        "scripted"
    }
}

/// A `Scripted` that other threads can use too.
#[cfg(any(test, feature = "fakes"))]
#[derive(Clone)]
pub struct Sharing(pub std::sync::Arc<std::sync::Mutex<Scripted>>);

#[cfg(any(test, feature = "fakes"))]
impl Sharing {
    pub fn new(answers: Vec<Result<String>>) -> Sharing {
        Sharing(std::sync::Arc::new(std::sync::Mutex::new(Scripted::new(answers))))
    }

    /// What it was asked so far.
    pub fn seen(&self) -> Vec<(String, String)> {
        self.0.lock().unwrap().seen.borrow().clone()
    }
}

#[cfg(any(test, feature = "fakes"))]
impl Rewriter for Sharing {
    fn rewrite(&self, system: &str, user: &str) -> Result<String> {
        self.0.lock().unwrap().rewrite(system, user)
    }

    fn model(&self) -> &str {
        "scripted"
    }

    fn share(&self) -> Option<Box<dyn Rewriter + Send>> {
        Some(Box::new(self.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Reply, Server};
    use serde_json::Value;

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
        // The scripted server has no more answers: the connection fails.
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
    fn cleanup_file_is_an_intro_then_one_rule_per_line() {
        let mut lines = CLEANUP.lines();
        assert!(!lines.next().unwrap().is_empty());
        let rest: Vec<&str> = lines.filter(|line| !line.trim().is_empty()).collect();
        assert_eq!(rest[0], "Rules:");
        assert!(rest[1..].iter().all(|line| line.starts_with("- ") && line.len() > 2));
        let medium = rest
            .iter()
            .filter(|line| line.starts_with("- Keep the speaker's own words"));
        assert_eq!(medium.count(), 1);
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
        // A stray list marker or number is not a cleanup of a sentence.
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
}
