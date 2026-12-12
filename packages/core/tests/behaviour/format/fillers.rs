use speechify_core::format::fillers::*;
use speechify_core::format::Edits;

fn run(text: &str) -> (String, u32) {
    let mut edits = Edits::default();
    let out = remove(text, &mut edits);
    (out, edits.fillers)
}

#[test]
fn strips_hesitations_and_fixes_the_punctuation_around_them() {
    assert_eq!(
        run("Um, I think, uh, we should go."),
        ("I think, we should go.".into(), 2)
    );
    assert_eq!(
        run("So uhm that works. Hmm, maybe."),
        ("So that works. Maybe.".into(), 2)
    );
    assert_eq!(run("Erm. Okay"), ("Okay".into(), 1));
}

#[test]
fn leaves_real_words_alone() {
    assert_eq!(run("The umbrella and the summer hum.").1, 0);
    assert_eq!(run("He had had enough, very very much.").1, 0);
}

#[test]
fn collapses_stutters() {
    assert_eq!(
        run("I I think the the plan is is fine"),
        ("I think the plan is fine".into(), 3)
    );
}
