use crate::Result;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::time::Duration;

#[derive(Clone)]
pub struct Http {
    agent: ureq::Agent,
}

fn explain(url: &str, error: ureq::Error) -> String {
    let host = url.split("//").nth(1).unwrap_or(url).split('/').next().unwrap_or(url);
    match error {
        ureq::Error::Timeout(_) => format!("{host} took too long to answer"),
        ureq::Error::ConnectionFailed | ureq::Error::Io(_) | ureq::Error::HostNotFound => {
            format!("Could not reach {host}. Is it running?")
        }
        other => format!("Request to {host} failed: {other}"),
    }
}

type Response = ureq::http::Response<ureq::Body>;

impl Http {
    /// `timeout` covers the whole request; downloads instead bound each read.
    pub fn new(timeout: Option<Duration>) -> Http {
        Self::with_timeouts(timeout, timeout.is_none().then_some(Duration::from_secs(30)))
    }

    fn with_timeouts(timeout: Option<Duration>, per_read: Option<Duration>) -> Http {
        let config = ureq::Agent::config_builder()
            .timeout_global(timeout)
            .timeout_per_read(per_read)
            .http_status_as_error(false)
            .build();
        Http { agent: config.into() }
    }

    fn check(url: &str, mut response: Response) -> Result<Response> {
        let status = response.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(response);
        }
        let body = response.body_mut().read_to_string().unwrap_or_default();
        // Model servers put the reason in {"error": "..."} or {"error": {"message": "..."}}.
        let detail = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|json| {
                let error = &json["error"];
                error.as_str().or_else(|| error["message"].as_str()).map(str::to_string)
            })
            .unwrap_or_else(|| body.chars().take(200).collect());
        Err(format!("{url} answered {status}: {}", detail.trim()))
    }

    fn json(url: &str, response: Response) -> Result<Value> {
        let text = Self::check(url, response)?
            .body_mut()
            .with_config()
            .limit(64 << 20)
            .read_to_string()
            .map_err(|e| explain(url, e))?;
        serde_json::from_str(&text).map_err(|_| format!("{url} did not answer with JSON"))
    }

    pub fn get_json(&self, url: &str, key: &str) -> Result<Value> {
        let mut request = self.agent.get(url);
        if !key.is_empty() {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        Self::json(url, request.call().map_err(|e| explain(url, e))?)
    }

    pub fn post_json(&self, url: &str, key: &str, body: &Value) -> Result<Value> {
        let mut request = self.agent.post(url);
        if !key.is_empty() {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        Self::json(url, request.send_json(body).map_err(|e| explain(url, e))?)
    }

    pub fn post_bytes(&self, url: &str, key: &str, content_type: &str, body: &[u8]) -> Result<Value> {
        let mut request = self.agent.post(url).header("Content-Type", content_type);
        if !key.is_empty() {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        Self::json(url, request.send(body).map_err(|e| explain(url, e))?)
    }

    pub fn post_lines(&self, url: &str, body: &Value, on_line: &mut dyn FnMut(Value) -> Result<()>) -> Result<()> {
        let response = Self::check(url, self.agent.post(url).send_json(body).map_err(|e| explain(url, e))?)?;
        for line in BufReader::new(response.into_body().into_reader()).lines() {
            let line = line.map_err(|_| format!("The connection to {url} dropped"))?;
            if let Ok(json) = serde_json::from_str(&line) {
                on_line(json)?;
            }
        }
        Ok(())
    }

    /// Downloads to `dest`, resuming a partial `dest.part` file. `progress`
    /// receives (bytes so far, total or 0) and returns false to cancel.
    pub fn download(&self, url: &str, destination: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<()> {
        let partial_path = destination.with_extension("part");
        let existing_bytes = std::fs::metadata(&partial_path)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        let mut request = self.agent.get(url);
        if existing_bytes > 0 {
            request = request.header("Range", format!("bytes={existing_bytes}-"));
        }
        let response = Self::check(url, request.call().map_err(|e| explain(url, e))?)?;
        // A server that ignores Range sends the whole file again.
        let resumed = response.status().as_u16() == 206;
        let length: u64 = response
            .headers()
            .get("content-length")
            .and_then(|header| header.to_str().ok())
            .and_then(|header| header.parse().ok())
            .unwrap_or(0);
        let mut downloaded_bytes = if resumed { existing_bytes } else { 0 };
        let total = if length > 0 { downloaded_bytes + length } else { 0 };
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(resumed)
            .truncate(!resumed)
            .open(&partial_path)
            .map_err(|e| format!("Could not write {}: {e}", partial_path.display()))?;
        let mut reader = response.into_body().into_reader();
        let mut buffer = vec![0u8; 1 << 16];
        loop {
            let read = reader
                .read(&mut buffer)
                .map_err(|_| "The download was interrupted. Try again to resume it.".to_string())?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])
                .map_err(|e| format!("Could not write {}: {e}", partial_path.display()))?;
            downloaded_bytes += read as u64;
            if !progress(downloaded_bytes, total) {
                return Err("Download cancelled".into());
            }
        }
        drop(file);
        std::fs::rename(&partial_path, destination)
            .map_err(|e| format!("Could not save {}: {e}", destination.display()))
    }
}

#[cfg(test)]
#[path = "../tests/unit/http.rs"]
mod tests;
