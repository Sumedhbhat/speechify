use super::{prompt, Hint, Recognizer};
use crate::audio::encode_wav;
use crate::http::Http;
use crate::Result;
use std::time::Duration;

#[derive(Clone)]
pub struct Remote {
    http: Http,
    url: String,
    key: String,
    model: String,
}

impl Remote {
    pub fn new(url: &str, key: &str, model: &str) -> Remote {
        // Allow a full 20-minute recording to upload and transcribe on a remote CPU.
        Self::with_timeout(url, key, model, Duration::from_secs(25 * 60))
    }

    pub fn with_timeout(url: &str, key: &str, model: &str, timeout: Duration) -> Remote {
        Remote {
            http: Http::new(Some(timeout)),
            url: url.trim().trim_end_matches('/').to_string(),
            key: key.into(),
            model: model.into(),
        }
    }
}

impl Recognizer for Remote {
    fn transcribe(&mut self, audio: &[f32], hint: &Hint) -> Result<String> {
        const BOUNDARY: &str = "speechify-7f3a9c1e5b2d";
        let mut body = Vec::new();
        let mut field = |name: &str, value: &str| {
            if !value.is_empty() {
                body.extend_from_slice(
                    format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                        .as_bytes(),
                );
            }
        };
        field("model", &self.model);
        field("language", hint.language);
        field("prompt", &prompt(hint));
        field("response_format", "json");
        body.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n").as_bytes());
        body.extend_from_slice(&encode_wav(audio));
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        let answer = self.http.post_bytes(
            &format!("{}/audio/transcriptions", self.url),
            &self.key,
            &format!("multipart/form-data; boundary={BOUNDARY}"),
            &body,
        )?;
        answer["text"]
            .as_str()
            .map(|text| text.trim().to_string())
            .ok_or_else(|| "The speech server sent no text".to_string())
    }

    fn name(&self) -> &str {
        &self.model
    }

    fn share(&mut self) -> Option<Box<dyn Recognizer + Send>> {
        Some(Box::new(self.clone()))
    }
}
