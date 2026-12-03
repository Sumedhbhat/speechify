use super::*;

fn run(text: &str) -> String {
    apply(text, &mut Edits::default())
}

#[test]
fn restated_numbers_and_days_replace_the_first_attempt() {
    assert_eq!(run("Let's do coffee at 2 actually 3"), "Let's do coffee at 3");
    assert_eq!(run("Let's do coffee at 2 pm, actually 3."), "Let's do coffee at 3 pm.");
    assert_eq!(run("Let's do coffee at 2 pm actually 3,"), "Let's do coffee at 3 pm");
    assert_eq!(run("Meet on Monday. No wait, Tuesday."), "Meet on Tuesday.");
    assert_eq!(
        run("Ship it in March, sorry, April. Thanks"),
        "Ship it in April. Thanks"
    );
    assert_eq!(run("I need five, no actually six copies"), "I need six copies");
}

#[test]
fn may_needs_calendar_or_mid_sentence_capitalisation() {
    assert_eq!(run("Send it in May, actually June."), "Send it in June.");
    assert_eq!(run("Send it in April, actually May."), "Send it in May.");
    assert_eq!(run("Send it in may, actually june."), "Send it in june.");
    assert_eq!(
        run("Send it on Friday, actually may."),
        "Send it on Friday, actually may."
    );
    for text in ["We may actually go.", "May I actually go?", "We may, actually might."] {
        assert_eq!(run(text), text);
    }
    assert_eq!(run("Send it in May, actually May."), "Send it in May.");
}

#[test]
fn restarts_replace_from_the_repeated_word() {
    assert_eq!(run("I'll go to the store, no wait, the mall."), "I'll go to the mall.");
    assert_eq!(run("We think, I mean, we know it works."), "We know it works.");
}

#[test]
fn erase_markers_drop_the_sentence() {
    assert_eq!(
        run("Send it today. Scratch that. Send it tomorrow."),
        "Send it tomorrow."
    );
    assert_eq!(
        run("Hello team. I will be late, never mind, I am on time."),
        "Hello team. I am on time."
    );
    assert_eq!(run("Scratch that"), "Scratch that");
}

#[test]
fn ordinary_uses_are_kept() {
    for text in [
        "I actually enjoyed the film.",
        "Sorry for the delay.",
        "I have 2 cats, actually 3 of them are still kittens today.",
        "The plan is good. I mean, the plan works for me.",
        "That is fine, actually no, forget it",
        "No. Wait for me",
        "Actually",
    ] {
        assert_eq!(run(text), text);
    }
}

#[test]
fn counts_each_correction_and_keeps_lines() {
    let mut edits = Edits::default();
    let out = apply("At 2 actually 3\nOn Monday, I mean Friday", &mut edits);
    assert_eq!(out, "At 3\nOn Friday");
    assert_eq!(edits.backtracks, 2);
}

#[test]
fn corrections_that_could_reach_into_earlier_text_are_noticed() {
    assert!(reaches_back("Scratch that. Ship on Friday."));
    assert!(reaches_back("um no wait, Friday"));
    assert!(reaches_back(
        "and we ship on the twentieth no actually the twenty first"
    ));
    assert!(reaches_back("Actually, Friday."));
    // An everyday "actually" later on is a new thought, not a fix.
    assert!(!reaches_back("We should actually ship it on Friday."));
    assert!(!reaches_back("The rest went well."));
    let far = format!("{} no wait, the tenth", "word ".repeat(20));
    assert!(!reaches_back(&far));
    // Erasing can chain backwards from anywhere.
    let chained = format!("{} scratch that. scratch that. Send it tomorrow.", "word ".repeat(20));
    assert!(reaches_back(&chained));
}
