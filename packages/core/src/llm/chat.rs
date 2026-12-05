use super::Rewriter;
use crate::http::Http;
use crate::trace::ModelTime;
use crate::Result;
use serde_json::{json, Value};
use std::time::Duration;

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

    fn uses_openai_api(&self) -> bool {
        self.url.ends_with("/v1")
    }

    pub fn models(&self) -> Result<Vec<String>> {
        let (path, list, field) =
            if self.uses_openai_api() { ("/models", "data", "id") } else { ("/api/tags", "models", "name") };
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
        if self.uses_openai_api() {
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
        if self.uses_openai_api() {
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
