mod cleaner;
mod context;
mod standalone;
mod steps;

pub(super) const PART_STEPS: &[&str] = &[
    "press_enter",
    "restart",
    "collapse",
    "fillers",
    "backtrack",
    "spoken",
    "numbers",
    "lists",
    "language_model",
    "regroup",
    "spelling",
    "replacements",
    "tidy",
    "style",
];
