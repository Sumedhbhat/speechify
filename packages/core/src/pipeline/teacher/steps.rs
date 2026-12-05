use super::TeacherStep;
use crate::pipeline::text::steps::{
    backtrack, collapse, fillers, joined_style, language_model, lists, numbers, press_enter, regroup, replacements,
    restart, spelling, spoken, style, tidy,
};
use crate::pipeline::text::{Scope, TextStepFactory};

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: press_enter::NAME,
        priority: press_enter::PRIORITY,
        scope: Scope::Piece,
        build: press_enter::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: restart::NAME,
        priority: restart::PRIORITY,
        scope: Scope::Piece,
        build: restart::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: collapse::NAME,
        priority: collapse::PRIORITY,
        scope: Scope::Piece,
        build: collapse::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: fillers::NAME,
        priority: fillers::PRIORITY,
        scope: Scope::Piece,
        build: fillers::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: backtrack::NAME,
        priority: backtrack::PRIORITY,
        scope: Scope::Piece,
        build: backtrack::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: spoken::NAME,
        priority: spoken::PRIORITY,
        scope: Scope::Piece,
        build: spoken::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: numbers::NAME,
        priority: numbers::PRIORITY,
        scope: Scope::Piece,
        build: numbers::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: lists::NAME,
        priority: lists::PRIORITY,
        scope: Scope::Piece,
        build: lists::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: language_model::NAME,
        priority: language_model::PRIORITY,
        scope: Scope::Piece,
        build: language_model::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: regroup::NAME,
        priority: regroup::PRIORITY,
        scope: Scope::Piece,
        build: regroup::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: spelling::NAME,
        priority: spelling::PRIORITY,
        scope: Scope::Piece,
        build: spelling::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: replacements::NAME,
        priority: replacements::PRIORITY,
        scope: Scope::Piece,
        build: replacements::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: tidy::NAME,
        priority: tidy::PRIORITY,
        scope: Scope::Piece,
        build: tidy::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: style::NAME,
        priority: style::PRIORITY,
        scope: Scope::Piece,
        build: style::build,
    })
}

inventory::submit! {
    TeacherStep(TextStepFactory {
        name: joined_style::NAME,
        priority: joined_style::PRIORITY,
        scope: Scope::Whole,
        build: joined_style::build,
    })
}
