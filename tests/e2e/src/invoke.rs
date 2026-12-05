use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use speechify_application::library::{Library, Rule, Settings};
use speechify_application::Result;
use speechify_core::store::{Dictation, Store};
use speechify_core::trace::Span;

#[derive(Deserialize)]
pub struct TestDictation {
    text: String,
    #[serde(default)]
    minutes_ago: i64,
    #[serde(default)]
    rewrite_ms: u32,
    #[serde(default)]
    command: bool,
    #[serde(default)]
    rewritten: bool,
    #[serde(default)]
    rewrite_model: String,
    #[serde(default)]
    trace: Vec<Span>,
}

#[derive(Deserialize)]
#[serde(tag = "command", content = "args", rename_all = "snake_case")]
pub enum Command {
    GetSettings,
    SaveSettings {
        settings: Box<Settings>,
    },
    GetStatus,
    Models,
    GetInsights,
    History {
        search: String,
        limit: u32,
        offset: u32,
    },
    AddTestDictations {
        entries: Vec<TestDictation>,
    },
    RecordTestReview {
        id: i64,
        heard: String,
        written: String,
        word_error_rate: f64,
    },
    EditDictation {
        id: i64,
        text: String,
    },
    FlagDictation {
        id: i64,
        flagged: bool,
    },
    DeleteDictations {
        ids: Option<Vec<i64>>,
    },
    DictationAudio {
        id: i64,
    },
    Dictionary,
    AddWord {
        heard: String,
        term: String,
    },
    RemoveWord {
        id: i64,
    },
    Suggestions,
    ResolveSuggestion {
        id: i64,
        accept: bool,
    },
    Rules,
    SaveRules {
        rules: Vec<Rule>,
    },
    Snippets,
    SaveSnippet {
        id: Option<i64>,
        trigger: String,
        expansion: String,
    },
    DeleteSnippet {
        id: i64,
    },
    Notes,
    SaveNote {
        id: Option<i64>,
        title: String,
        body: String,
    },
    DeleteNote {
        id: i64,
    },
    TryFormat {
        text: String,
        app: String,
    },
}

fn to_value(value: impl Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

fn no_value(result: Result<()>) -> Result<Value> {
    result.map(|()| Value::Null)
}

impl Command {
    pub fn execute(self, library: &Library) -> Result<Value> {
        match self {
            Self::GetSettings => to_value(library.settings()),
            Self::SaveSettings { settings } => no_value(library.save_settings(&settings, |_| Ok(()))),
            Self::GetStatus => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "platform": std::env::consts::OS,
                "wayland": false,
                "shortcuts": true,
                "updates": false,
                "speech_ready": false,
                "speech_device": "",
                "speech_error": "",
                "rewrite_reachable": false,
                "rewrite_models": [],
                "microphones": [],
            })),
            Self::Models => to_value(library.speech_models()),
            Self::GetInsights => to_value(library.insights()?),
            Self::History { search, limit, offset } => to_value(library.history(&search, limit, offset)?),
            Self::AddTestDictations { entries } => {
                let now = super::local_clock();
                let store = Store::open(&library.database())?;
                for entry in entries {
                    store.add_dictation(&Dictation {
                        created_at: now.now - entry.minutes_ago * 60,
                        offset_min: now.offset_min,
                        words: entry.text.split_whitespace().count() as u32,
                        rewrite_ms: entry.rewrite_ms,
                        command: entry.command,
                        rewritten: entry.rewritten,
                        rewrite_model: entry.rewrite_model,
                        trace: entry.trace,
                        raw: entry.text.clone(),
                        text: entry.text,
                        ..Dictation::default()
                    })?;
                }
                Ok(Value::Null)
            }
            Self::RecordTestReview {
                id,
                heard,
                written,
                word_error_rate,
            } => no_value(Store::open(&library.database())?.save_review(
                id,
                &heard,
                &written,
                word_error_rate,
                super::local_clock(),
            )),
            Self::EditDictation { id, text } => to_value(library.edit_dictation(id, &text)?),
            Self::FlagDictation { id, flagged } => no_value(library.flag_dictation(id, flagged)),
            Self::DeleteDictations { ids } => no_value(library.delete_dictations(ids.as_deref())),
            Self::DictationAudio { id } => to_value(library.recording(id)?),
            Self::Dictionary => to_value(library.dictionary()?),
            Self::AddWord { heard, term } => no_value(library.add_word(&heard, &term)),
            Self::RemoveWord { id } => no_value(library.remove_word(id)),
            Self::Suggestions => to_value(library.suggestions()?),
            Self::ResolveSuggestion { id, accept } => no_value(library.resolve_suggestion(id, accept)),
            Self::Rules => to_value(library.rules()),
            Self::SaveRules { rules } => no_value(library.save_rules(&rules)),
            Self::Snippets => to_value(library.snippets()?),
            Self::SaveSnippet { id, trigger, expansion } => to_value(library.save_snippet(id, &trigger, &expansion)?),
            Self::DeleteSnippet { id } => no_value(library.delete_snippet(id)),
            Self::Notes => to_value(library.notes()?),
            Self::SaveNote { id, title, body } => to_value(library.save_note(id, &title, &body)?),
            Self::DeleteNote { id } => no_value(library.delete_note(id)),
            Self::TryFormat { text, app } => to_value(library.try_format(&text, &app)),
        }
    }
}
