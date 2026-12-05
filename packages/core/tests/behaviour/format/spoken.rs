use speechify_core::format::spoken::*;

#[test]
fn line_commands_become_breaks() {
    assert_eq!(
        apply("Hi Asha, new line. Thanks for the notes"),
        "Hi Asha\nThanks for the notes"
    );
    assert_eq!(
        apply("First part. New paragraph. Second part."),
        "First part\n\nSecond part."
    );
    assert_eq!(apply("one skip a line two"), "One\nTwo");
}

#[test]
fn layout_nouns_stay_in_natural_sentences() {
    for text in [
        "We should discuss the new line of credit.",
        "We launched a new line of products.",
        "Read the next line of the poem.",
        "Write a new paragraph about it.",
        "The new paragraph is clearer.",
        "New paragraph on the economy.",
    ] {
        assert_eq!(apply(text), text);
    }
    assert_eq!(apply("milk new line eggs"), "Milk\nEggs");
    assert_eq!(leading_break("New paragraph, the results"), Some("\n\n"));
    assert_eq!(leading_break("um new line eggs"), Some("\n"));
    assert_eq!(leading_break(" next line. Eggs"), Some("\n"));
    assert_eq!(leading_break("New paragraph on the economy"), None);
    assert_eq!(leading_break("Eggs, new line"), None);
    assert_eq!(apply("new line."), "");
    assert_eq!(apply("milk new paragraph eggs"), "Milk\n\nEggs");
    assert_eq!(apply("new paragraph."), "");
}

#[test]
fn spoken_marks_become_punctuation() {
    assert_eq!(apply("hello comma how are you question mark"), "Hello, how are you?");
    assert_eq!(apply("Great exclamation point Done full stop"), "Great! Done.");
    assert_eq!(
        apply("Note colon bring ID semicolon arrive early"),
        "Note: bring ID; arrive early"
    );
}

#[test]
fn talking_about_punctuation_keeps_the_words() {
    assert_eq!(apply("Remove the comma after hello"), "Remove the comma after hello");
    assert_eq!(apply("Add a question mark there"), "Add a question mark there");
}
