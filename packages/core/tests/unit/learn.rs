use super::*;

fn heard(words: &[(&str, f32)]) -> Vec<Heard> {
    words
        .iter()
        .map(|(word, p)| Heard {
            word: (*word).into(),
            p: *p,
        })
        .collect()
}

#[test]
fn sound_alike_fixes_are_recognition_errors_and_rewordings_are_not() {
    for (from, to) in [
        ("sumit bat", "Sumedh Bhat"),
        ("cube control", "kubectl"),
        ("github", "GitHub"),
        ("ekanatha", "Ekanatham"),
        ("vikram", "Vikraam"),
    ] {
        assert!(sounds_alike(from, to), "{from} -> {to}");
    }
    for (from, to) in [
        ("open", "close"),
        ("thursday", "wednesday"),
        ("send", "delete"),
        ("yes", "no"),
        ("", "x"),
    ] {
        assert!(!sounds_alike(from, to), "{from} -> {to}");
    }
    // Every letter has a sound class; c softens before e, i and y.
    assert_eq!(
        sound("Jumping over the quick brown fox, lazy dog, cinema")
            .iter()
            .collect::<String>(),
        "JVMBVMKVFVRTVKVKBRVMFVSLVSVTVKSVMVMV"
    );
}

#[test]
fn certainty_takes_each_word_at_its_surest_and_needs_every_word() {
    let said = heard(&[("cube", 0.4), ("control,", 0.9), ("tonight", 0.99)]);
    assert_eq!(certainty("cube control", &said), Some(0.4));
    assert_eq!(certainty("Tonight.", &said), Some(0.99));
    assert_eq!(certainty("kubectl", &said), None);
    assert_eq!(certainty("cube control", &[]), None);
    assert_eq!(certainty("", &said), None);
    // An unsure "sumit" elsewhere does not make the confident one unsure,
    // and two "sumit"s do not stand in for a missing "bat".
    let twice = heard(&[("Sumit", 0.2), ("Sumit", 0.9)]);
    assert_eq!(certainty("sumit", &twice), Some(0.9));
    assert_eq!(certainty("sumit bat", &twice), None);
}

#[test]
fn names_are_learned_ordinary_words_are_only_suggested_and_facts_never() {
    let unsure = heard(&[
        ("sumit", 0.45),
        ("bat", 0.7),
        ("increase", 0.2),
        ("include", 0.2),
        ("tuesday", 0.2),
        ("github", 0.3),
    ]);
    let sure = heard(&[("sumit", 0.95), ("bat", 0.97)]);
    let said = "ask sumit bat to increase and include it on tuesday in github";
    let judge = |from: &str, to: &str, heard: &[Heard]| evidence(&Replacement::new(from, to), said, heard);
    assert_eq!(judge("sumit bat", "Sumedh Bhat", &unsure), Evidence::Strong);
    assert_eq!(judge("sumit bat", "Sumedh Bhat", &sure), Evidence::Repeat);
    assert_eq!(judge("sumit bat", "Sumedh Bhat", &[]), Evidence::Repeat);
    assert_eq!(judge("sumit", "Sumedh", &unsure), Evidence::Strong);
    assert_eq!(judge("github", "GitHub", &unsure), Evidence::Strong);
    // Ordinary words that sound alike: possibly a mishearing, possibly a
    // change of mind. Only the user can say, so they are only suggested.
    assert_eq!(judge("increase", "decrease", &unsure), Evidence::Ask);
    assert_eq!(judge("include", "exclude", &unsure), Evidence::Ask);
    assert_eq!(judge("cube control", "kubectl", &unsure), Evidence::Ask);
    // A capital at the start of a sentence does not make a word a name.
    let opening = evidence(
        &Replacement::new("increase", "Decrease"),
        "Increase the volume",
        &unsure,
    );
    assert_eq!(opening, Evidence::Ask);
    let after_stop = evidence(&Replacement::new("increase", "Decrease"), "Done. Increase it", &unsure);
    assert_eq!(after_stop, Evidence::Ask);
    // A name the recogniser already capitalised, mid-sentence, is still a name.
    assert_eq!(
        evidence(&Replacement::new("kerr", "Kher"), "Please ask Kerr now", &[]),
        Evidence::Repeat
    );
    // Other scripts and symbols cannot be compared by sound: suggested, not dropped.
    assert_eq!(judge("सुमित", "सुमेध", &unsure), Evidence::Ask);
    assert_eq!(judge("see plus plus", "C++", &unsure), Evidence::Ask);
    // Facts and meaning changes are never learned.
    assert_eq!(judge("tuesday", "Thursday", &unsure), Evidence::None);
    assert_eq!(judge("ten", "eleven", &unsure), Evidence::None);
    assert_eq!(judge("open", "close", &unsure), Evidence::None);
    assert_eq!(judge("sumit", "Rahul", &unsure), Evidence::None);
}

#[test]
fn number_words_are_never_vocabulary() {
    assert!(corrections("order three boxes today", "order two boxes today").is_empty());
}

fn pairs(before: &str, after: &str) -> Vec<(String, String)> {
    corrections(before, after).into_iter().map(|r| (r.from, r.to)).collect()
}

#[test]
fn learns_names_and_terms() {
    assert_eq!(
        pairs(
            "Ask Sumit Bat to deploy on cube control today.",
            "Ask Sumedh Bhat to deploy on kubectl today."
        ),
        vec![
            ("sumit bat".into(), "Sumedh Bhat".into()),
            ("cube control".into(), "kubectl".into())
        ]
    );
    assert_eq!(
        pairs("push it to github now", "push it to GitHub now"),
        vec![("github".into(), "GitHub".into())]
    );
    assert_eq!(
        pairs(
            "we use see plus plus for the engine code",
            "we use C++ for the engine code"
        ),
        vec![("see plus plus".into(), "C++".into())]
    );
}

#[test]
fn ignores_rewording_numbers_and_code() {
    assert!(pairs("I will go there today", "I shall go there tomorrow").is_empty());
    assert!(pairs("it costs 500 rupees", "it costs 700 rupees").is_empty());
    assert!(pairs("open the config file", "open src/config.rs file").is_empty());
    assert!(pairs("see the site", "see https://example.com").is_empty());
    assert!(pairs("a b c d e f", "totally different words written here now").is_empty());
    assert!(pairs("hello there", "hello there friend").is_empty());
    assert!(pairs("Hello there.", "hello there").is_empty());
    assert!(pairs("call the one two three four team", "call the Zephyr team").is_empty());
}

#[test]
fn repeated_corrections_are_reported_once() {
    assert_eq!(
        pairs(
            "sumit and sumit met rahul and vikram",
            "Sumedh and Sumedh met rahul and vikram"
        )
        .len(),
        1
    );
    assert_eq!(
        pairs("use github and github daily ok", "use GitHub and GitHub daily ok").len(),
        1
    );
}

#[test]
fn one_sighting_needs_a_nearby_name_and_independent_spelling() {
    let known = vec!["GitHub".into(), "Kher".into(), "Shorts".into(), "Ekanatham".into()];
    assert!(corroborated(
        &Replacement::new("kerr", "Kher"),
        "Ask Kerr about the film",
        &known
    ));
    assert!(corroborated(
        &Replacement::new("githab", "GitHub"),
        "Use Githab for this",
        &known
    ));
    assert!(!corroborated(
        &Replacement::new("shorts", "Shorts"),
        "Composition of shorts",
        &known
    ));
    assert!(!corroborated(
        &Replacement::new("ekanatha", "Ekanatham"),
        "Ask Ekanatha",
        &[]
    ));
    assert!(!corroborated(
        &Replacement::new("kerr", "Kher"),
        "Kerr asked about it",
        &known
    ));
    assert!(!corroborated(&Replacement::new("kerr", "GitHub"), "Ask Kerr", &known));
    assert!(!corroborated(
        &Replacement::new("may", "May"),
        "It May rain",
        &["May".into()]
    ));
}

#[test]
fn spots_names_and_terms() {
    assert_eq!(
        notable_terms("Tell Priya the Kubernetes rollout on GitHub is done. Then call HDFC about it. iPhone too."),
        vec!["Priya", "Kubernetes", "GitHub", "HDFC", "iPhone"]
    );
    assert!(notable_terms("The first one. I think so. Go to src/Main.rs or R2D2").is_empty());
}
