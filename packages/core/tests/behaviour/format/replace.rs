use speechify_core::format::replace::*;

fn run(text: &str, pairs: &[(&str, &str)]) -> (String, Vec<usize>) {
    let list: Vec<Replacement> = pairs.iter().map(|(a, b)| Replacement::new(a, b)).collect();
    apply_replacements(text, &list)
}

#[test]
fn whole_words_any_case_longest_first() {
    let rules = [("sumit", "Sumedh"), ("sumit bat", "Sumedh Bhat"), ("k8s", "Kubernetes")];
    assert_eq!(
        run("Ask Sumit Bat about K8S, not sumit.", &rules),
        ("Ask Sumedh Bhat about Kubernetes, not Sumedh.".into(), vec![0, 1, 2])
    );
    assert_eq!(
        run("summits and Sumit's laptop", &rules).0,
        "summits and Sumedh's laptop"
    );
}

#[test]
fn contractions_and_partial_words_are_skipped() {
    assert_eq!(
        run("I can't scan the can.", &[("can", "tin")]).0,
        "I can't scan the tin."
    );
    assert_eq!(run("don't", &[("t", "x")]), ("don't".into(), vec![]));
}

#[test]
fn snippets_match_through_recogniser_punctuation() {
    let rules = [("my email address", "me@example.com"), ("c++", "C++")];
    assert_eq!(
        run("Send it to my email, address please. I write c++.", &rules).0,
        "Send it to me@example.com please. I write C++."
    );
}

#[test]
fn empty_rules_change_nothing() {
    assert_eq!(run("hello", &[]), ("hello".into(), vec![]));
    assert_eq!(run("hello", &[(" ", "x")]), ("hello".into(), vec![]));
}

#[test]
fn invalid_longer_rules_do_not_hide_valid_shorter_rules() {
    assert_eq!(
        run("foo barista foo bar", &[("foo bar", "long"), ("foo", "short")]),
        ("short barista long".into(), vec![0, 1])
    );
    assert_eq!(
        run("foo barista", &[("foo bar", "long"), ("barista", "B")]),
        ("foo B".into(), vec![1])
    );
}
