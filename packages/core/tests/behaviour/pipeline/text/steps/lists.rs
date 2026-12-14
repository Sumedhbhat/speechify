use super::run;
use speechify_core::pipeline::text::CleanStep;
use speechify_core::settings::Settings;

#[test]
fn a_spoken_enumeration_becomes_a_numbered_list() {
    let (text, context) = run(
        CleanStep::Lists,
        Settings::default(),
        "one buy milk two call mom three pay bills",
    );
    assert_eq!(text, "1. Buy milk\n2. Call mom\n3. Pay bills");
    assert_eq!((context.edits.lists, context.edits.total()), (1, 1));
}

#[test]
fn prose_quantities_are_not_a_list() {
    let said = "I have one dog and two cats and three birds";
    let (text, context) = run(CleanStep::Lists, Settings::default(), said);
    assert_eq!(text, said);
    assert_eq!(context.edits.total(), 0);
}
