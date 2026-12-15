use crate::Platform;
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

const HOLD_NOT_TAP: Duration = Duration::from_millis(300);

pub enum Trigger {
    Hold(Key),
    UntilNextTap {
        key: Key,
        stage: TapStage,
        pressed: Instant,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TapStage {
    StillHeld,
    Listening,
    Closing,
}

impl Trigger {
    pub fn until_next_tap(key: Key) -> Trigger {
        Trigger::UntilNextTap {
            key,
            stage: TapStage::StillHeld,
            pressed: Instant::now(),
        }
    }

    pub fn still_on(&mut self, platform: &impl Platform) -> bool {
        match self {
            Trigger::Hold(key) => platform.key_held(*key),
            Trigger::UntilNextTap { key, stage, pressed } => {
                let held = platform.key_held(*key);
                let held_long = *stage == TapStage::StillHeld && pressed.elapsed() >= HOLD_NOT_TAP;
                if !held && held_long {
                    return false;
                }
                *stage = match (*stage, held) {
                    (TapStage::StillHeld | TapStage::Listening, false) => TapStage::Listening,
                    (TapStage::Listening | TapStage::Closing, true) => TapStage::Closing,
                    (TapStage::Closing, false) => return false,
                    (TapStage::StillHeld, true) => TapStage::StillHeld,
                };
                true
            }
        }
    }

    pub fn cancels_short_presses(&self) -> bool {
        matches!(self, Trigger::Hold(_))
    }
}

pub fn pressed_within(platform: &impl Platform, key: Key, window: Duration, poll: Duration) -> bool {
    let deadline = Instant::now() + window;
    while Instant::now() < deadline {
        if platform.key_held(key) {
            return true;
        }
        std::thread::sleep(poll);
    }
    false
}
