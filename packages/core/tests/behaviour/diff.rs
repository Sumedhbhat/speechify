use speechify_core::diff::*;

#[test]
fn aligns_and_groups_changes() {
    assert_eq!(
        align("Ask Sumit Bat about it.", "Ask Sumedh Bhat about it today"),
        vec![
            AlignmentOperation::Same("Ask", "Ask"),
            AlignmentOperation::Change(vec!["Sumit", "Bat"], vec!["Sumedh", "Bhat"]),
            AlignmentOperation::Same("about", "about"),
            AlignmentOperation::Same("it.", "it"),
            AlignmentOperation::Change(vec![], vec!["today"]),
        ]
    );
    assert_eq!(
        align("a b c", "a c"),
        vec![
            AlignmentOperation::Same("a", "a"),
            AlignmentOperation::Change(vec!["b"], vec![]),
            AlignmentOperation::Same("c", "c")
        ]
    );
    assert_eq!(align("", ""), vec![]);
}

#[test]
fn word_error_rate_counts_edits() {
    assert_eq!(word_error_rate("the quick brown fox", "The quick, brown fox!"), 0.0);
    assert_eq!(word_error_rate("the quick brown fox", "the quick red fox"), 0.25);
    assert_eq!(word_error_rate("one two", "one"), 0.5);
    assert_eq!(word_error_rate("", ""), 0.0);
    assert_eq!(word_error_rate("", "extra"), 1.0);
    assert_eq!(word_error_rate("a", "b c d"), 3.0);
    assert_eq!(words(" - hi -- there "), vec!["hi", "there"]);
}
