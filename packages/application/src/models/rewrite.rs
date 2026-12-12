use super::progress::{Progress, Throttle};
use serde::Serialize;
use speechify_core::llm::Chat;
use speechify_core::settings::Settings;
use speechify_core::Result;
use std::time::Duration;

#[derive(Debug, Serialize)]
pub struct RewriteStatus {
    pub reachable: bool,
    pub models: Vec<String>,
}

fn chat(settings: &Settings, model: &str, seconds: u64) -> Chat {
    Chat::new(
        &settings.rewrite.url,
        &settings.rewrite.key,
        model,
        Duration::from_secs(seconds),
    )
}

pub fn rewrite_status(settings: &Settings) -> RewriteStatus {
    let models = chat(settings, &settings.rewrite.model, 2).models();
    RewriteStatus {
        reachable: models.is_ok(),
        models: models.unwrap_or_default(),
    }
}

pub struct Pull {
    chat: Chat,
    model: String,
}

pub fn pull_rewrite_model(settings: &Settings, model: &str) -> Result<Pull> {
    let chat = chat(settings, model, 10);
    chat.models()?;
    Ok(Pull {
        chat,
        model: model.into(),
    })
}

impl Pull {
    pub fn run(self, mut report: impl FnMut(Progress)) {
        let mut throttle = Throttle(None);
        let result = self.chat.pull(&mut |done, total| {
            if throttle.due() {
                report(Progress {
                    id: self.model.clone(),
                    done,
                    total,
                    finished: false,
                    error: String::new(),
                });
            }
        });
        report(Progress {
            id: self.model,
            done: 0,
            total: 0,
            finished: true,
            error: result.err().unwrap_or_default(),
        });
    }
}
