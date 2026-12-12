pub mod backtrack;
pub mod collapse;
pub mod fillers;
pub mod joined_style;
pub mod language_model;
pub mod lists;
pub mod numbers;
pub mod press_enter;
pub mod regroup;
pub mod replacements;
pub mod restart;
pub mod spelling;
pub mod spoken;
pub mod style;
pub mod tidy;

use super::TextContext;
use crate::settings::{Cleanup, Settings};

fn formatting(settings: &Settings, context: &TextContext) -> bool {
    !context.literal() && (context.rewritten || settings.rewrite.level != Cleanup::None)
}
