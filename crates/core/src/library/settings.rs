use crate::Key;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Settings {
    pub cleanup: bool,
    pub bar: bool,
    pub key: Key,
    pub hands_free: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cleanup: true,
            bar: true,
            key: Key::RightShift,
            hands_free: false,
        }
    }
}
