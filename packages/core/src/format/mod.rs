#[cfg(feature = "fakes")]
pub mod backtrack;
#[cfg(not(feature = "fakes"))]
pub(crate) mod backtrack;
#[cfg(feature = "fakes")]
pub mod fillers;
#[cfg(not(feature = "fakes"))]
pub(crate) mod fillers;
#[cfg(feature = "fakes")]
pub mod lists;
#[cfg(not(feature = "fakes"))]
pub(crate) mod lists;
#[cfg(feature = "fakes")]
pub mod numbers;
#[cfg(not(feature = "fakes"))]
pub(crate) mod numbers;
#[cfg(feature = "fakes")]
pub mod replace;
#[cfg(not(feature = "fakes"))]
pub(crate) mod replace;
#[cfg(feature = "fakes")]
pub mod restart;
#[cfg(not(feature = "fakes"))]
pub(crate) mod restart;
#[cfg(feature = "fakes")]
pub mod spelling;
#[cfg(not(feature = "fakes"))]
pub(crate) mod spelling;
#[cfg(feature = "fakes")]
pub mod spoken;
#[cfg(not(feature = "fakes"))]
pub(crate) mod spoken;
#[cfg(feature = "fakes")]
pub mod style;
#[cfg(not(feature = "fakes"))]
pub(crate) mod style;
#[cfg(feature = "fakes")]
pub mod tidy;
#[cfg(not(feature = "fakes"))]
pub(crate) mod tidy;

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
