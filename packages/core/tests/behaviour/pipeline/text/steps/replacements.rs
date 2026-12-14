use super::{apply, heard, raw_mode, services};
use speechify_core::context::Category;
use speechify_core::pipeline::text::{CleanStep, Part};
use speechify_core::settings::Settings;
use speechify_core::store::{Clock, Store};

const NOW: Clock = Clock {
    now: 1_800_000_000,
    offset_min: 330,
};

fn vocabulary() -> Store {
    let store = Store::memory();
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    store.save_snippet(None, "my email", "me@example.com").unwrap();
    store
}

#[test]
fn dictionary_corrections_and_snippets_apply_and_each_counts_as_a_fix() {
    let store = vocabulary();
    let mut context = heard(Part::Dictation, Category::Other, "tell sumit to write to my email");
    let text = apply(
        CleanStep::Replacements,
        &services(Settings::default(), &store),
        &mut context,
    );
    assert_eq!(text, "tell Sumedh to write to me@example.com");
    assert_eq!((context.edits.replacements, context.edits.total()), (2, 2));
    let mut fired = context.fired.clone();
    fired.sort();
    assert_eq!(fired, [0, 1]);
}

#[test]
fn the_users_own_words_apply_in_literal_destinations_and_raw_mode() {
    let store = vocabulary();
    for (settings, category) in [(Settings::default(), Category::Terminal), (raw_mode(), Category::Other)] {
        let mut context = heard(Part::Dictation, category, "echo my email");
        let text = apply(CleanStep::Replacements, &services(settings, &store), &mut context);
        assert_eq!(text, "echo me@example.com");
        assert_eq!(context.fired, [1]);
    }
}

#[test]
fn words_without_a_match_fire_nothing() {
    let store = vocabulary();
    let mut context = heard(Part::Dictation, Category::Other, "nothing to change");
    let text = apply(
        CleanStep::Replacements,
        &services(Settings::default(), &store),
        &mut context,
    );
    assert_eq!(text, "nothing to change");
    assert!(context.fired.is_empty());
    assert_eq!(context.edits.total(), 0);
}
