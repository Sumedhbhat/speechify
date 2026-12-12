use super::steps::{heard, services};
use super::{A, B, DISCARD, KEEP, WHOLE};
use speechify_core::context::Category;
use speechify_core::pipeline::text::{Part, Scope, TextChain};
use speechify_core::settings::Settings;
use speechify_core::store::Store;

fn run(factories: &[&'static speechify_core::pipeline::text::TextStepFactory], scope: Scope, said: &str) -> String {
    let store = Store::memory();
    let services = services(Settings::default(), &store);
    let mut context = heard(Part::Dictation, Category::Other, said);
    TextChain::build(factories, &services).run(scope, said.into(), &mut context, None)
}

#[test]
fn steps_run_in_the_order_given_each_on_the_last_ones_text() {
    assert_eq!(run(&[&A, &B], Scope::Part, "x"), "x a b");
    assert_eq!(run(&[&B, &A], Scope::Part, "x"), "x b a");
}

#[test]
fn only_the_steps_of_the_scope_asked_for_run() {
    assert_eq!(run(&[&WHOLE, &A, &B], Scope::Part, "x"), "x a b");
    assert_eq!(run(&[&WHOLE, &A, &B], Scope::Whole, "x"), "x a");
    assert_eq!(run(&[], Scope::Part, "x"), "x");
}

#[test]
fn nothing_runs_once_there_are_no_spoken_words() {
    assert_eq!(run(&[&A, &B], Scope::Part, ""), "");
}

#[test]
fn a_discarded_dictation_stops_the_chain() {
    assert_eq!(run(&[&A, &DISCARD, &B], Scope::Part, "x"), "");
}

#[test]
fn each_step_is_recorded_with_its_text_only_when_it_changed_something() {
    let store = Store::memory();
    let services = services(Settings::default(), &store);
    let mut context = heard(Part::Dictation, Category::Other, "x");
    let mut record = vec![];
    let chain = TextChain::build(&[&A, &KEEP, &DISCARD, &B], &services);
    chain.run(Scope::Part, "x".into(), &mut context, Some(&mut record));
    let ran: Vec<_> = record
        .iter()
        .map(|run| {
            (
                run.stage,
                run.step,
                run.changed,
                run.before.as_str(),
                run.after.as_str(),
            )
        })
        .collect();
    assert_eq!(
        ran,
        [
            ("text", "a", true, "x", "x a"),
            ("text", "keep", false, "", ""),
            ("text", "discard", true, "x a", ""),
        ]
    );
    assert!(record.windows(2).all(|pair| pair[0].start <= pair[1].start));
}

#[test]
fn nothing_is_recorded_when_records_are_not_wanted() {
    let store = Store::memory();
    let services = services(Settings::default(), &store);
    let mut context = heard(Part::Dictation, Category::Other, "x");
    let chain = TextChain::build(&[&A], &services);
    let mut record = vec![];
    assert_eq!(chain.run(Scope::Part, "x".into(), &mut context, None), "x a");
    chain.run(Scope::Whole, "x".into(), &mut context, Some(&mut record));
    assert!(record.is_empty());
}
