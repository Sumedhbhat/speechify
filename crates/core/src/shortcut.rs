use crate::Platform;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Key {
    #[default]
    RightShift,
    RightAlt,
    RightControl,
}

pub enum Trigger {
    Hold(Key),
    UntilNextTap { key: Key, released: bool },
}

impl Trigger {
    pub fn until_next_tap(key: Key) -> Trigger {
        Trigger::UntilNextTap { key, released: false }
    }

    pub fn still_on(&mut self, platform: &impl Platform) -> bool {
        match self {
            Trigger::Hold(key) => platform.key_held(*key),
            Trigger::UntilNextTap { key, released } => {
                let held = platform.key_held(*key);
                *released |= !held;
                !(*released && held)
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
