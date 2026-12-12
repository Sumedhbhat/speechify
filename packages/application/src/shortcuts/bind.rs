use super::Shortcut;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bind {
    PushToTalk,
    HandsFree,
    Command,
    PasteLast,
    CopyLast,
    Cancel,
}

impl Bind {
    pub(super) const ALL: [Bind; 6] = [
        Bind::PushToTalk,
        Bind::HandsFree,
        Bind::Command,
        Bind::PasteLast,
        Bind::CopyLast,
        Bind::Cancel,
    ];

    pub(super) fn shortcut(self, hotkeys: &speechify_core::settings::Hotkeys) -> &str {
        match self {
            Bind::PushToTalk => &hotkeys.push_to_talk,
            Bind::HandsFree => &hotkeys.hands_free,
            Bind::Command => &hotkeys.command,
            Bind::PasteLast => &hotkeys.paste_last,
            Bind::CopyLast => &hotkeys.copy_last,
            Bind::Cancel => &hotkeys.cancel,
        }
    }

    pub fn is_modifier_only(self, hotkeys: &speechify_core::settings::Hotkeys) -> bool {
        Shortcut::parse(self.shortcut(hotkeys)).is_ok_and(|shortcut| shortcut.chord.modifiers_only())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Down(Bind),
    Up(Bind),
    Released,
}
