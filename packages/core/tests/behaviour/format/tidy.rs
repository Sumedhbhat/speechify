use speechify_core::format::tidy::*;

#[test]
fn collapses_spaces_but_keeps_lines() {
    assert_eq!(collapse("  a   b \n  c  "), "a b\nc");
}

#[test]
fn capitalizes_sentences_and_lines() {
    assert_eq!(
        tidy("hello there. how are you?\nfine"),
        "Hello there. How are you?\nFine"
    );
    assert_eq!(tidy("version 3.5 is out"), "Version 3.5 is out");
    assert_eq!(capitalize(""), "");
}

#[test]
fn repairs_punctuation_left_by_other_passes() {
    assert_eq!(tidy("so , I went .  home"), "So, I went. Home");
    assert_eq!(tidy("milk,. eggs"), "Milk. Eggs");
    assert_eq!(tidy("milk,, eggs;, tea"), "Milk, eggs; tea");
    assert_eq!(tidy("really?. yes!, ok:."), "Really? Yes! Ok:");
    assert_eq!(tidy(", well\n, then"), "Well\nThen");
    assert_eq!(tidy("1. first"), "1. First");
}
