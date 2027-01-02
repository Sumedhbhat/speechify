use speechify_core::{Term, TextPipeline};

fn cleaned(text: &str) -> String {
    TextPipeline::rules().apply(text).text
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

fn with_words(text: &str, terms: &[(&str, &[&str])], cleanup: bool) -> String {
    let terms: Vec<Term> = terms
        .iter()
        .map(|(written, heard)| Term {
            written: (*written).into(),
            heard: heard.iter().map(|form| (*form).into()).collect(),
        })
        .collect();
    TextPipeline::for_dictation(cleanup, &terms, None).apply(text).text
}

#[test]
fn your_words_replace_what_was_misheard() {
    let terms: &[(&str, &[&str])] = &[
        ("Priya", &["pria", "pre ya", "priya"]),
        ("Kubernetes", &["cooper netties"]),
        ("PostgreSQL", &[]),
        ("Pre-release", &["pre ya know"]),
    ];
    let words = |text| with_words(text, terms, false);
    assert_eq!(
        words("Ask pria about the cooper netties setup."),
        "Ask Priya about the Kubernetes setup."
    );
    assert_eq!(
        words("We moved to postgresql, (pre ya) said."),
        "We moved to PostgreSQL, (Priya) said."
    );
    assert_eq!(
        words("pria's laptop and priya’s desk"),
        "Priya's laptop and Priya’s desk"
    );
    assert_eq!(words("pre ya know it"), "Pre-release it");
    assert_eq!(words("A priority prior to that."), "A priority prior to that.");
    assert_eq!(words("pre, ya know.\npre\nya"), "pre, ya know.\npre\nya");
}

#[test]
fn terms_with_symbols_keep_their_own_spelling() {
    let terms: &[(&str, &[&str])] = &[
        ("C++", &["c plus plus"]),
        (".NET", &["dot net"]),
        ("Dr.", &[]),
        ("R&D", &["r & d"]),
        ("@priya", &[]),
    ];
    let words = |text| with_words(text, terms, false);
    assert_eq!(
        words("I wrote it in C++ and plan c failed."),
        "I wrote it in C++ and plan c failed."
    );
    assert_eq!(words("c plus plus, dot net and .NET."), "C++, .NET and .NET.");
    assert_eq!(words("Dr. Lee runs r & d."), "Dr. Lee runs R&D.");
    assert_eq!(words("Ping @Priya now."), "Ping @priya now.");
    assert_eq!(words("cafe\u{301} is not C"), "cafe\u{301} is not C");
}

#[test]
fn ordinary_words_and_untouched_text_are_left_alone() {
    let terms: &[(&str, &[&str])] = &[
        ("Will", &[]),
        ("IT", &[]),
        ("US", &["u s"]),
        ("Priya", &["pria"]),
        ("Example", &["cafe"]),
        ("Cr\u{e8}me br\u{fb}l\u{e9}e", &[]),
    ];
    let words = |text| with_words(text, terms, false);
    assert_eq!(words("I will call you."), "I will call you.");
    assert_eq!(
        words("I think it is fine and it's done. Tell us."),
        "I think it is fine and it's done. Tell us."
    );
    assert_eq!(words("made in the u s"), "made in the US");
    assert_eq!(words("Wait ... what  ,  x"), "Wait ... what  ,  x");
    assert_eq!(words("Hi  there ,\tfriend !\r\npria"), "Hi  there ,\tfriend !\r\nPriya");
    assert_eq!(words("cafe\u{301} opens"), "cafe\u{301} opens");
    assert_eq!(
        words("a cre\u{300}me bru\u{302}le\u{301}e please"),
        "a Cr\u{e8}me br\u{fb}l\u{e9}e please"
    );
}

#[test]
fn cleanup_cannot_break_your_words() {
    let terms: &[(&str, &[&str])] = &[
        ("Uber", &["uh ber"]),
        ("Bora Bora", &[]),
        ("kubectl", &["cube control"]),
        ("npm", &[]),
        ("UM", &[]),
        ("Priya", &["pria"]),
    ];
    let words = |text| with_words(text, terms, true);
    assert_eq!(words("call an uh ber now"), "Call an Uber now");
    assert_eq!(
        words("we flew to bora bora, uh, last year"),
        "We flew to Bora Bora, last year"
    );
    assert_eq!(words("cube control get pods"), "kubectl get pods");
    assert_eq!(words("um, npm install it"), "npm install it");
    assert_eq!(
        words("UM is a university, um, in Michigan."),
        "UM is a university, in Michigan."
    );
    assert_eq!(words("the pria pria said"), "The Priya said");
}

#[test]
fn a_looser_alias_never_eats_a_terms_symbols() {
    let terms: &[(&str, &[&str])] = &[
        ("C++", &[]),
        ("See", &["c"]),
        (".NET", &[]),
        ("Network", &["net"]),
        ("Dr.", &["doctor"]),
        ("iPhone", &["eye phone"]),
        ("Hello", &["pre ya"]),
        ("\u{85}", &["hi"]),
    ];
    let words = |text| with_words(text, terms, false);
    assert_eq!(words("c++ and C# and c."), "C++ and C# and See.");
    assert_eq!(words("use .net on the net"), "use .NET on the Network");
    assert_eq!(words("Ask the doctor."), "Ask the Dr.");
    assert_eq!(words("EYE PHONE\u{2019}S screen"), "iPhone\u{2019}S screen");
    assert_eq!(words("pre\u{85}ya hi"), "pre\u{85}ya hi");
}

#[test]
fn cleanup_keeps_names_you_saved_even_when_they_look_like_fillers_or_stutters() {
    let terms: &[(&str, &[&str])] = &[("Um", &["eom"]), ("foo foo", &["fufu"])];
    let words = |text| with_words(text, terms, true);
    assert_eq!(words("call eom tomorrow"), "Call Um tomorrow");
    assert_eq!(words("fufu"), "foo foo");
}
