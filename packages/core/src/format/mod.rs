pub mod backtrack;
pub mod fillers;
pub mod lists;
pub mod numbers;
pub mod replace;
pub mod restart;
pub mod spelling;
pub mod spoken;
pub mod style;
pub mod tidy;

pub(crate) use backtrack::reaches_back;
pub(crate) use fillers::remove as remove_fillers;
pub(crate) use lists::enumerated;
pub use numbers::{group_digits, is_number_word};
pub use replace::{apply_replacements, Replacement};
pub(crate) use spoken::leading_break;
pub use style::apply_style;
pub use tidy::tidy;

use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edits {
    pub fillers: u32,
    pub backtracks: u32,
    pub lists: u32,
    pub numbers: u32,
    pub replacements: u32,
    pub spellings: u32,
}

impl Edits {
    pub fn total(&self) -> u32 {
        self.fillers + self.backtracks + self.lists + self.numbers + self.replacements + self.spellings
    }
}
