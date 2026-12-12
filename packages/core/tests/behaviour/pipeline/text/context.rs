use speechify_core::context::{Category, Target};
use speechify_core::pipeline::text::{Part, TextContext};

#[test]
fn a_dictation_is_its_own_last_part_with_nothing_said_before() {
    let context = TextContext::new(Part::Dictation, "", &Target::default(), Category::Other);
    assert!(context.dictation() && context.last());
    assert_eq!(context.said(), 0);
    assert!(!context.literal());
}

#[test]
fn a_block_knows_what_was_said_before_it_and_whether_it_ends_the_dictation() {
    let early = TextContext::new(
        Part::Block { said: 42, last: false },
        "",
        &Target::default(),
        Category::Code,
    );
    assert!(!early.dictation() && !early.last() && early.literal());
    assert_eq!(early.said(), 42);
    let last = TextContext::new(
        Part::Block { said: 42, last: true },
        "",
        &Target::default(),
        Category::Work,
    );
    assert!(last.last() && !last.literal());
}

#[test]
fn hearing_counts_the_words_and_a_correction_keeps_the_count() {
    let mut context = TextContext::new(Part::Dictation, "Before.", &Target::default(), Category::Other);
    context.hear("one two three");
    assert_eq!((context.spoken.as_str(), context.words), ("one two three", 3));
    context.correct("three");
    assert_eq!((context.spoken.as_str(), context.words), ("three", 3));
    assert_eq!(context.before, "Before.");
    assert_eq!(context.edits.total(), 0);
    assert!(!context.press_enter && !context.rewritten && !context.discarded);
}
