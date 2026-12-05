use speechify_core::format::lists::*;
use speechify_core::format::Edits;

fn run(text: &str) -> String {
    apply(text, &mut Edits::default())
}

#[test]
fn cardinal_markers() {
    assert_eq!(
        run("One, buy milk. Two, call mom. Three, pay bills."),
        "1. Buy milk\n2. Call mom\n3. Pay bills"
    );
    assert_eq!(run("1. Buy milk 2. Call mom"), "1. Buy milk\n2. Call mom");
    assert_eq!(
        run("the list is one buy milk two call mom three pay bills"),
        "The list is:\n1. Buy milk\n2. Call mom\n3. Pay bills"
    );
    assert_eq!(run("Number one, speed. Number two, accuracy."), "1. Speed\n2. Accuracy");
}

#[test]
fn ordinal_markers_with_intro_and_outro() {
    assert_eq!(
        run("We need three things. First, a laptop. Second, a charger. And third, a bag. Let me know if that works."),
        "We need three things:\n1. A laptop\n2. A charger\n3. A bag\n\nLet me know if that works."
    );
    assert_eq!(run("First of all, thanks. Secondly, sorry."), "1. Thanks\n2. Sorry");
}

#[test]
fn multi_sentence_items_keep_the_tail() {
    assert_eq!(
        run("First, read it. Then sign. Second, send it. Keep a copy."),
        "1. Read it. Then sign\n2. Send it. Keep a copy"
    );
}

#[test]
fn bullets() {
    assert_eq!(
        run("Agenda: bullet point budget, next bullet hiring, bullet roadmap."),
        "Agenda:\n- Budget\n- Hiring\n- Roadmap"
    );
    assert_eq!(run("bullet one bullet"), "bullet one bullet");
    assert_eq!(run("a bullet train"), "a bullet train");
}

#[test]
fn ordinary_sentences_are_not_lists() {
    for text in [
        "I have one dog and two cats",
        "The first time I saw two of them",
        "One two three testing",
        "First, thank you all.",
        "One, two.",
        "Call me at 1 or 2 pm",
        "line one\nline two",
    ] {
        assert_eq!(run(text), text);
    }
}

#[test]
fn enumeration_evidence_requires_items_not_ordinary_numbers() {
    assert!(enumerated("First, check the invoice. Second, pay the supplier."));
    assert!(enumerated("bullet rice bullet tea"));
    assert!(!enumerated("I have one meeting and two calls today"));
    assert!(!enumerated("The second train arrives after the first"));
}

#[test]
fn counts() {
    let mut edits = Edits::default();
    apply("One, a. Two, b.", &mut edits);
    assert_eq!(edits.lists, 1);
}

#[test]
fn three_prose_quantities_are_not_enumerations() {
    let text = "I have one dog and two cats and three birds";
    assert_eq!(run(text), text);
    assert!(!enumerated(text));
    assert_eq!(
        run("one buy milk two call mom three pay bills"),
        "1. Buy milk\n2. Call mom\n3. Pay bills"
    );
}
