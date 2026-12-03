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
        let source = crate::format::remove_fillers(&crate::asr::strip_tags(raw), &mut crate::format::Edits::default());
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
#[path = "../tests/unit/llm.rs"]
mod tests;
