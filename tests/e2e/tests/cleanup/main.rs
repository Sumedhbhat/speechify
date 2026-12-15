use speechify_core::{Settings, TextPipeline, Word};

fn cleaned(text: &str) -> String {
    TextPipeline::rules().apply(text)
}

#[test]
fn fillers_are_removed_and_the_sentence_still_reads() {
    let text = cleaned("Um, so uh I think we should go with the second option.");
    assert_eq!(text, "So I think we should go with the second option.");
    assert_eq!(cleaned("Erm. Okay."), "Okay.");
    assert_eq!(cleaned("Uh, um."), "");
    assert_eq!(cleaned("That is done, um."), "That is done.");
    assert_eq!(cleaned("Hello\num next line"), "Hello\nNext line");
    assert_eq!(cleaned("Hi , um."), "Hi.");
    assert_eq!(cleaned("It works. Um, the next thing."), "It works. The next thing.");
}

#[test]
fn words_that_only_look_like_fillers_stay() {
    assert_eq!(cleaned("Go to the ER."), "Go to the ER.");
    assert_eq!(cleaned("Cut it to 5 mm."), "Cut it to 5 mm.");
    assert_eq!(cleaned("Ah, I see."), "Ah, I see.");
}

#[test]
fn stutters_collapse_but_words_meant_twice_stay() {
    assert_eq!(cleaned("I I think the the plan is fine."), "I think the plan is fine.");
    assert_eq!(cleaned("It works. The the plan holds."), "It works. The plan holds.");
    assert_eq!(cleaned("What it is is simple."), "What it is is simple.");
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
fn names_paths_and_links_keep_their_shape() {
    assert_eq!(cleaned("iPhone sales rose."), "iPhone sales rose.");
    assert_eq!(
        cleaned("open .env and https://example.com/a_b"),
        "Open .env and https://example.com/a_b"
    );
    assert_eq!(cleaned("hello , world ."), "Hello, world.");
    assert_eq!(cleaned("src/ holds it, use /etc etc."), "src/ holds it, use /etc etc.");
    assert_eq!(cleaned("one\rtwo\u{2028}three"), "One\nTwo\nThree");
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

fn with_words(text: &str, words: &[(&str, &[&str])]) -> String {
    let words: Vec<Word> = words
        .iter()
        .map(|(written, heard)| Word {
            written: (*written).into(),
            heard: heard.iter().map(|form| (*form).into()).collect(),
        })
        .collect();
    let settings = Settings {
        cleanup: false,
        ..Settings::default()
    };
    TextPipeline::for_settings(&settings, &words).apply(text)
}

#[test]
fn your_words_replace_what_was_misheard_and_fix_their_case() {
    let words: &[(&str, &[&str])] = &[
        ("Priya", &["pria", "pre ya"]),
        ("Kubernetes", &["cooper netties"]),
        ("PostgreSQL", &[]),
    ];
    assert_eq!(
        with_words("Ask pria about the cooper netties setup.", words),
        "Ask Priya about the Kubernetes setup."
    );
    assert_eq!(
        with_words("We moved to postgresql, (pre ya) said.", words),
        "We moved to PostgreSQL, (Priya) said."
    );
    assert_eq!(
        with_words("A priority prior to that.", words),
        "A priority prior to that."
    );
    assert_eq!(with_words("pre, ya know.", words), "pre, ya know.");
}
