use speechify_core::TextPipeline;

fn cleaned(text: &str) -> String {
    TextPipeline::rules().apply(text)
}

#[test]
fn fillers_are_removed_and_the_sentence_still_reads() {
    let text = cleaned("Um, so uh I think we should go with the second option.");
    assert_eq!(text, "So I think we should go with the second option.");
    assert_eq!(cleaned("Erm. Okay."), "Okay.");
    assert_eq!(cleaned("Uh, um."), "");
}

#[test]
fn stutters_collapse_but_words_meant_twice_stay() {
    assert_eq!(
        cleaned("I I think the the plan is is fine."),
        "I think the plan is fine."
    );
    assert_eq!(
        cleaned("He had had enough, very very much."),
        "He had had enough, very very much."
    );
    assert_eq!(
        cleaned("We need to fix the login, the login page bug."),
        "We need to fix the login, the login page bug."
    );
}

#[test]
fn ordinary_sentences_and_line_breaks_are_left_alone() {
    let text = "Hi Priya,\nThanks for the update. I'll review it today.";
    assert_eq!(cleaned(text), text);
    assert_eq!(
        cleaned("Actually, I think we're fine with the current plan."),
        "Actually, I think we're fine with the current plan."
    );
}
