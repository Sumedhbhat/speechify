use crate::{FakeChat, Hold, Published};
use serde::Deserialize;
use speechify_core::{Entry, Library, Result, Settings, Term};
use std::io::Write;
use std::path::Path;

const HISTORY: &str = "history.jsonl";

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Seed {
    pub settings: Option<Settings>,
    pub vocabulary: Vec<Term>,
    pub history: Vec<Entry>,
    pub language_model: Option<LanguageModel>,
    pub keyboard_fails: Option<String>,
    pub download: bool,
    pub blocked: Vec<String>,
    pub installed: Option<String>,
    pub releases: Published,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LanguageModel {
    pub answer: Option<String>,
    pub held: bool,
}

impl LanguageModel {
    pub fn serve(self) -> (FakeChat, Hold) {
        let hold = if self.held { Hold::default() } else { Hold::open() };
        let answering = hold.clone();
        let chat = FakeChat::answering(move |said| {
            answering.wait();
            self.answer.clone().unwrap_or_else(|| said.to_string())
        });
        (chat, hold)
    }
}

impl Seed {
    pub fn plant(&self, data: &Path, chat: Option<&FakeChat>) -> Result<()> {
        let library = Library::open(data)?;
        let mut settings = self.settings.clone().unwrap_or_default();
        if let Some(chat) = chat {
            settings.polish_url.clone_from(&chat.url);
        }
        library.set_settings(settings)?;
        library.set_vocabulary(&self.vocabulary)?;
        let mut history = std::fs::File::create(data.join(HISTORY))?;
        for entry in self.history.iter().rev() {
            writeln!(history, "{}", serde_json::to_string(entry)?)?;
        }
        for name in &self.blocked {
            std::fs::create_dir_all(data.join(name))?;
        }
        Ok(())
    }
}
