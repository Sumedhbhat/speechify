use crate::{KeyEvent, Settings};
use serde::{Deserialize, Deserializer, Serialize};
use std::time::{Duration, Instant};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub enum Key {
    #[default]
    RightShift,
    RightAlt,
    RightControl,
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Key, D::Error> {
        Ok(match String::deserialize(deserializer)?.as_str() {
            "RightAlt" => Key::RightAlt,
            "RightControl" => Key::RightControl,
            _ => Key::RightShift,
        })
    }
}

const SHORTEST_HOLD: Duration = Duration::from_millis(300);
const DOUBLE_TAP: Duration = Duration::from_millis(400);

#[derive(Clone, Copy)]
pub enum Gesture {
    Start,
    Finish,
    Cancel,
}

#[derive(Clone, Copy)]
enum Stage {
    Idle { tapped: Option<Instant> },
    Holding { since: Instant },
    SecondTap { since: Instant },
    HandsFree,
    ClosingTap,
}

const IDLE: Stage = Stage::Idle { tapped: None };

pub struct Shortcut {
    key: Key,
    stage: Stage,
}

impl Shortcut {
    pub fn new() -> Shortcut {
        Shortcut {
            key: Key::default(),
            stage: IDLE,
        }
    }

    pub fn on(&mut self, event: KeyEvent, settings: &Settings) -> Option<Gesture> {
        if matches!(self.stage, Stage::Idle { .. }) {
            self.key = settings.key;
        }
        if event.key != self.key {
            return None;
        }
        let since = |earlier: Instant| event.at.duration_since(earlier);
        let doubled = |tapped: Option<Instant>| tapped.is_some_and(|tapped| since(tapped) <= DOUBLE_TAP);
        let (stage, gesture) = match (self.stage, event.down) {
            (Stage::Idle { tapped }, true) if settings.hands_free && doubled(tapped) => {
                (Stage::SecondTap { since: event.at }, Some(Gesture::Start))
            }
            (Stage::Idle { .. }, true) => (Stage::Holding { since: event.at }, Some(Gesture::Start)),
            (Stage::Holding { since: pressed }, false) if since(pressed) < SHORTEST_HOLD => {
                let tapped = Some(event.at);
                (Stage::Idle { tapped }, Some(Gesture::Cancel))
            }
            (Stage::SecondTap { since: pressed }, false) if since(pressed) < SHORTEST_HOLD => (Stage::HandsFree, None),
            (Stage::HandsFree, true) => (Stage::ClosingTap, None),
            (Stage::Holding { .. } | Stage::SecondTap { .. } | Stage::ClosingTap, false) => {
                (IDLE, Some(Gesture::Finish))
            }
            (unchanged, _) => (unchanged, None),
        };
        self.stage = stage;
        gesture
    }

    pub fn key_down(&self) -> bool {
        matches!(
            self.stage,
            Stage::Holding { .. } | Stage::SecondTap { .. } | Stage::ClosingTap
        )
    }

    pub fn stop_hands_free(&mut self) {
        if matches!(self.stage, Stage::HandsFree) {
            self.stage = IDLE;
        }
    }
}
