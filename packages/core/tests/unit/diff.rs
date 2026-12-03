use super::*;

#[test]
fn aligns_and_groups_changes() {
    assert_eq!(
        align("Ask Sumit Bat about it.", "Ask Sumedh Bhat about it today"),
        vec![
            Op::Same("Ask", "Ask"),
            Op::Change(vec!["Sumit", "Bat"], vec!["Sumedh", "Bhat"]),
            Op::Same("about", "about"),
            Op::Same("it.", "it"),
            Op::Change(vec![], vec!["today"]),
        ]
    );
    assert_eq!(
        align("a b c", "a c"),
        vec![Op::Same("a", "a"), Op::Change(vec!["b"], vec![]), Op::Same("c", "c")]
    );
    assert_eq!(align("", ""), vec![]);
}

#[test]
fn word_error_rate() {
    assert_eq!(wer("the quick brown fox", "The quick, brown fox!"), 0.0);
    assert_eq!(wer("the quick brown fox", "the quick red fox"), 0.25);
    assert_eq!(wer("one two", "one"), 0.5);
    assert_eq!(wer("", ""), 0.0);
    assert_eq!(wer("", "extra"), 1.0);
    assert_eq!(wer("a", "b c d"), 3.0);
    assert_eq!(words(" - hi -- there "), vec!["hi", "there"]);
}
