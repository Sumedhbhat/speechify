//! User settings. Every field has a default so older files keep loading.

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    pub speech_model: String,
    pub cleanup_model: String,
    pub teacher_speech_model: String,
    pub teacher_cleanup_model: String,
}

pub static DEFAULTS: LazyLock<Defaults> =
    LazyLock::new(|| serde_json::from_str(include_str!("../defaults.json")).expect("packages/core/defaults.json"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    #[default]
    Formal,
    Casual,
    VeryCasual,
    Excited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Spelling {
    #[default]
    Indian,
    American,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NumberSystem {
    #[default]
    Indian,
    International,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Cleanup {
    None,
    #[default]
    Light,
    Medium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Retention {
    #[default]
    Keep,
    Day,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Unload {
    Never,
    Immediately,
    #[default]
    #[serde(rename = "after_15_minutes")]
    After15Minutes,
    #[serde(rename = "after_30_minutes")]
    After30Minutes,
    #[serde(rename = "after_45_minutes")]
    After45Minutes,
    #[serde(rename = "after_1_hour")]
    After1Hour,
}

impl Unload {
    pub fn after_ms(self) -> Option<u64> {
        let minutes = match self {
            Unload::Never => return None,
            Unload::Immediately => 0,
            Unload::After15Minutes => 15,
            Unload::After30Minutes => 30,
            Unload::After45Minutes => 45,
            Unload::After1Hour => 60,
        };
        Some(minutes * 60_000)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub push_to_talk: String,
    pub hands_free: String,
    pub command: String,
    pub paste_last: String,
    pub copy_last: String,
    pub cancel: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        let mac = cfg!(target_os = "macos");
        let pick = |other: &str, on_mac: &str| if mac { on_mac } else { other }.to_string();
        Self {
            // Hold to talk, double-tap to keep talking. Only the right Shift,
            // so the left one stays free for typing.
            push_to_talk: "Right Shift".into(),
            // Double-tap covers hands-free; Right Shift+Space would catch typing.
            hands_free: String::new(),
            command: pick("Ctrl+Meta+Alt", "Ctrl+Alt+Meta"),
            paste_last: pick("Alt+Shift+Z", "Ctrl+Meta+V"),
            copy_last: pick("Alt+Shift+X", "Ctrl+Meta+C"),
            cancel: "Escape".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Styles {
    pub personal: Style,
    pub work: Style,
    pub email: Style,
    pub other: Style,
}

impl Default for Styles {
    fn default() -> Self {
        Self {
            personal: Style::Casual,
            work: Style::Formal,
            email: Style::Formal,
            other: Style::Formal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Speech {
    pub device: String,
    pub language: String,
    pub remote_url: String,
    pub remote_key: String,
    pub remote_model: String,
    pub unload: Unload,
}

impl Default for Speech {
    fn default() -> Self {
        Self {
            device: "auto".into(),
            language: "en".into(),
            remote_url: String::new(),
            remote_key: String::new(),
            remote_model: "whisper-large-v3-turbo".into(),
            unload: Unload::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rewrite {
    pub level: Cleanup,
    pub enabled: bool,
    pub url: String,
    pub key: String,
    pub model: String,
    pub timeout_ms: u64,
    pub min_words: usize,
}

impl Default for Rewrite {
    fn default() -> Self {
        Self {
            level: Cleanup::Light,
            enabled: true,
            url: "http://127.0.0.1:11434".into(),
            key: String::new(),
            model: DEFAULTS.cleanup_model.clone(),
            timeout_ms: 6000,
            min_words: 6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Teacher {
    pub enabled: bool,
    pub hour: u32,
    pub rewrite_model: String,
    pub learn_after: u32,
    pub batch: usize,
}

impl Default for Teacher {
    fn default() -> Self {
        Self {
            enabled: true,
            hour: 2,
            rewrite_model: DEFAULTS.teacher_cleanup_model.clone(),
            learn_after: 2,
            batch: 200,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkeys: Hotkeys,
    pub styles: Styles,
    pub speech: Speech,
    pub rewrite: Rewrite,
    pub teacher: Teacher,
    pub spelling: Spelling,
    pub numbers: NumberSystem,
    pub microphone: String,
    pub sounds: bool,
    pub mute_while_dictating: bool,
    pub show_bar_always: bool,
    pub launch_at_login: bool,
    pub retention: Retention,
    pub keep_audio: bool,
    pub auto_learn: bool,
    pub press_enter: bool,
    pub theme: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkeys: Hotkeys::default(),
            styles: Styles::default(),
            speech: Speech::default(),
            rewrite: Rewrite::default(),
            teacher: Teacher::default(),
            spelling: Spelling::Indian,
            numbers: NumberSystem::Indian,
            microphone: String::new(),
            sounds: true,
            mute_while_dictating: false,
            show_bar_always: true,
            launch_at_login: true,
            retention: Retention::Keep,
            keep_audio: true,
            auto_learn: true,
            press_enter: false,
            theme: "system".into(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/settings.rs"]
mod tests;
