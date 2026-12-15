use crate::Result;
use serde_json::{Value, json};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);
const KEEP_ALIVE: &str = "30m";

#[derive(Clone)]
pub struct Chat {
    url: String,
    model: String,
    agent: ureq::Agent,
}

impl Chat {
    pub fn new(url: &str, model: &str) -> Chat {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .build()
            .into();
        Chat {
            url: url.trim().trim_end_matches('/').to_string(),
            model: model.trim().to_string(),
            agent,
        }
    }

    fn speaks_openai(&self) -> bool {
        self.url.ends_with("/v1")
    }

    pub fn warm(&self) -> Result<()> {
        if self.speaks_openai() {
            return Ok(());
        }
        let body = json!({"model": self.model, "keep_alive": KEEP_ALIVE});
        self.post("/api/generate", &body).map(|_| ())
    }

    pub fn ask(&self, system: &str, user: &str) -> Result<String> {
        let messages = json!([{"role": "system", "content": system}, {"role": "user", "content": user}]);
        let answer = if self.speaks_openai() {
            let body = json!({"model": self.model, "messages": messages, "temperature": 0, "stream": false});
            self.post("/chat/completions", &body)?["choices"][0]["message"]["content"].take()
        } else {
            let body = json!({
                "model": self.model,
                "messages": messages,
                "stream": false,
                "keep_alive": KEEP_ALIVE,
                "options": {"temperature": 0}
            });
            self.post("/api/chat", &body)?["message"]["content"].take()
        };
        answer
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| "the language model sent no text".into())
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value> {
        let mut response = self
            .agent
            .post(&format!("{}{path}", self.url))
            .header("content-type", "application/json")
            .send(serde_json::to_string(body)?)?;
        let status = response.status();
        let text = response.body_mut().read_to_string()?;
        if !status.is_success() {
            return Err(format!("the language model answered {status}: {}", text.trim()).into());
        }
        Ok(serde_json::from_str(&text)?)
    }
}
