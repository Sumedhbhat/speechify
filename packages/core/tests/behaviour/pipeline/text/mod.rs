mod chain;
mod context;
mod part;
mod step;
mod steps;

use speechify_core::pipeline::text::{Scope, TextContext, TextStep, TextStepFactory};
use speechify_core::services::Services;

pub struct Append(&'static str);

impl TextStep for Append {
    fn apply(&self, text: String, _: &mut TextContext) -> String {
        format!("{text}{}", self.0)
    }
}

pub struct Keep;

impl TextStep for Keep {
    fn apply(&self, text: String, _: &mut TextContext) -> String {
        text
    }
}

pub struct Discard;

impl TextStep for Discard {
    fn apply(&self, _: String, context: &mut TextContext) -> String {
        context.discarded = true;
        String::new()
    }
}

fn append_a<'a>(_: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(Append(" a"))
}

fn append_b<'a>(_: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(Append(" b"))
}

fn keep<'a>(_: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(Keep)
}

fn discard<'a>(_: &Services<'a>) -> Box<dyn TextStep + 'a> {
    Box::new(Discard)
}

pub static A: TextStepFactory = TextStepFactory {
    name: "a",
    priority: 20,
    scope: Scope::Part,
    build: append_a,
};

pub static B: TextStepFactory = TextStepFactory {
    name: "b",
    priority: 10,
    scope: Scope::Part,
    build: append_b,
};

pub static WHOLE: TextStepFactory = TextStepFactory {
    name: "whole",
    priority: 5,
    scope: Scope::Whole,
    build: append_a,
};

pub static KEEP: TextStepFactory = TextStepFactory {
    name: "keep",
    priority: 10,
    scope: Scope::Part,
    build: keep,
};

pub static DISCARD: TextStepFactory = TextStepFactory {
    name: "discard",
    priority: 30,
    scope: Scope::Part,
    build: discard,
};
