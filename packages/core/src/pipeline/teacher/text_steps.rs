use super::TeacherStep;
use crate::pipeline::text::steps::{
    backtrack, collapse, fillers, language_model, lists, numbers, press_enter, regroup, replacements, restart,
    spelling, spoken, style, tidy,
};

inventory::submit! {
    TeacherStep(press_enter::STEP)
}

inventory::submit! {
    TeacherStep(restart::STEP)
}

inventory::submit! {
    TeacherStep(collapse::STEP)
}

inventory::submit! {
    TeacherStep(fillers::STEP)
}

inventory::submit! {
    TeacherStep(backtrack::STEP)
}

inventory::submit! {
    TeacherStep(spoken::STEP)
}

inventory::submit! {
    TeacherStep(numbers::STEP)
}

inventory::submit! {
    TeacherStep(lists::STEP)
}

inventory::submit! {
    TeacherStep(language_model::STEP)
}

inventory::submit! {
    TeacherStep(regroup::STEP)
}

inventory::submit! {
    TeacherStep(spelling::STEP)
}

inventory::submit! {
    TeacherStep(replacements::STEP)
}

inventory::submit! {
    TeacherStep(tidy::STEP)
}

inventory::submit! {
    TeacherStep(style::STEP)
}
