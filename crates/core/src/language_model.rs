use crate::Result;
use crate::text::Rewriter;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(15);
const SHOWN_ERROR_CHARS: usize = 200;
const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];

static WARMING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

#[derive(Clone)]
pub struct Chat {
    url: String,
    model: String,
    agent: ureq::Agent,
    timeout: Duration,
}

impl Chat {
    pub fn new(url: &str, model: &str) -> Chat {
        Chat::with_timeout(url, model, TIMEOUT)
    }

    pub fn with_timeout(url: &str, model: &str, timeout: Duration) -> Chat {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .proxy(None)
            .http_status_as_error(false)
            .build()
            .into();
        Chat {
            url: url.trim().trim_end_matches('/').to_string(),
            model: model.trim().to_string(),
            agent,
            timeout,
        }
    }

    fn speaks_openai(&self) -> bool {
        self.url.ends_with("/v1")
    }

    pub fn warm_up(&self) {
        let server = format!("{} {}", self.url, self.model);
        let starting = |warming: &mut Option<HashSet<String>>| warming.get_or_insert_default().insert(server.clone());
        if self.speaks_openai() || !starting(&mut WARMING.lock().unwrap_or_else(PoisonError::into_inner)) {
            return;
        }
        let chat = self.clone();
        std::thread::spawn(move || {
            let _ = chat.post("/api/generate", &json!({"model": chat.model}));
            if let Some(warming) = WARMING.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
                warming.remove(&server);
            }
        });
    }

    fn ask(&self, system: &str, user: &str) -> Result<String> {
        let messages = json!([{"role": "system", "content": system}, {"role": "user", "content": user}]);
        let (answer, content, finish) = if self.speaks_openai() {
            let body = json!({"model": self.model, "messages": messages, "temperature": 0, "stream": false});
            let answer = self.post("/chat/completions", &body)?;
            (answer, "/choices/0/message/content", "/choices/0/finish_reason")
        } else {
            let body =
                json!({"model": self.model, "messages": messages, "stream": false, "options": {"temperature": 0}});
            (self.post("/api/chat", &body)?, "/message/content", "/done_reason")
        };
        if answer.pointer(finish).and_then(Value::as_str) == Some("length") {
            return Err("the language model's answer was cut short".into());
        }
        answer
            .pointer(content)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "the language model's answer had no text".into())
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value> {
        self.check_destination()?;
        let unreachable = |error: ureq::Error| match error {
            ureq::Error::Timeout(_) => format!(
                "the language model at {} took longer than {} seconds",
                self.url,
                self.timeout.as_secs_f32()
            ),
            other => format!("couldn't reach the language model at {}: {other}", self.url),
        };
        let mut response = self
            .agent
            .post(&format!("{}{path}", self.url))
            .header("content-type", "application/json")
            .send(serde_json::to_string(body)?)
            .map_err(unreachable)?;
        let status = response.status();
        let text = response.body_mut().read_to_string().map_err(unreachable)?;
        if !status.is_success() {
            let shown: String = text.trim().chars().take(SHOWN_ERROR_CHARS).collect();
            return Err(format!("the language model at {} answered {status}: {shown}", self.url).into());
        }
        serde_json::from_str(&text)
            .map_err(|_| format!("the language model at {} didn't answer in JSON", self.url).into())
    }

    fn check_destination(&self) -> Result<()> {
        let Some((scheme, rest)) = self.url.split_once("://") else {
            return Err(format!("the language model address {:?} needs http:// or https://", self.url).into());
        };
        let host = rest.split(['/', '?']).next().unwrap_or_default();
        let host =
            host.rsplit_once(':').map_or(
                host,
                |(name, port)| {
                    if port.chars().all(|c| c.is_ascii_digit()) { name } else { host }
                },
            );
        let local = LOOPBACK_HOSTS.contains(&host);
        match scheme {
            "https" => Ok(()),
            "http" if local => Ok(()),
            "http" => Err(
                "a language model on another machine needs an https:// address, so dictations aren't sent in the clear"
                    .into(),
            ),
            _ => Err(format!("the language model address {:?} needs http:// or https://", self.url).into()),
        }
    }
}

impl Rewriter for Chat {
    fn rewrite(&self, system: &str, user: &str) -> Result<String> {
        self.ask(system, user)
    }
}
