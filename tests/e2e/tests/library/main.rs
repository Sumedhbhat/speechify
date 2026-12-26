use speechify_core::{Event, Feedback, Key, Library, Remembering, Settings, Term, TextPipeline};
use std::path::PathBuf;

struct Ignore;

impl Feedback for Ignore {
    fn report(&mut self, _: Event) {}
}

fn fresh_library(name: &str) -> (PathBuf, Library) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let library = Library::open(&dir).unwrap();
    (dir, library)
}

#[test]
fn finished_dictations_are_kept_newest_first() {
    let (_, library) = fresh_library("history");
    let mut ignore = Ignore;
    let mut feedback = Remembering::new(&library, &mut ignore);
    feedback.report(Event::Finished("First note.".into()));
    feedback.report(Event::Cancelled);
    feedback.report(Event::Finished(String::new()));
    feedback.report(Event::Finished("Second note has four words.".into()));
    let history = library.history(10).unwrap();
    let texts: Vec<&str> = history.iter().map(|entry| entry.text.as_str()).collect();
    assert_eq!(texts, ["Second note has four words.", "First note."]);
    assert_eq!(history[0].words, 5);
}

#[test]
fn settings_are_saved_and_turn_cleanup_off() {
    let (dir, library) = fresh_library("settings");
    assert_eq!(library.settings(), Settings::default());
    library
        .set_settings(Settings {
            cleanup: false,
            ..Settings::default()
        })
        .unwrap();
    let reopened = Library::open(&dir).unwrap();
    assert!(!reopened.settings().cleanup);
    let raw = "Um, I I think so.";
    assert_eq!(
        TextPipeline::for_dictation(reopened.settings().cleanup, &[], None)
            .apply(raw)
            .text,
        raw
    );
}

#[test]
fn the_chosen_key_and_hands_free_survive_a_restart() {
    let (dir, library) = fresh_library("key");
    for key in [Key::RightAlt, Key::RightControl, Key::RightShift] {
        let chosen = Settings {
            key,
            hands_free: true,
            ..Settings::default()
        };
        library.set_settings(chosen.clone()).unwrap();
        assert_eq!(Library::open(&dir).unwrap().settings(), chosen);
    }
}

#[test]
fn a_damaged_history_line_loses_only_itself() {
    let (dir, library) = fresh_library("damaged");
    library.record("Before the crash.").unwrap();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(dir.join("history.jsonl"))
        .unwrap();
    std::io::Write::write_all(&mut file, b"{\"text\":\"cut of\xff").unwrap();
    let reopened = Library::open(&dir).unwrap();
    reopened.record("After the crash.").unwrap();
    let texts: Vec<String> = reopened
        .history(10)
        .unwrap()
        .into_iter()
        .map(|entry| entry.text)
        .collect();
    assert_eq!(texts, ["After the crash.", "Before the crash."]);
}

fn term(written: &str, heard: &[&str]) -> Term {
    Term {
        written: written.into(),
        heard: heard.iter().map(|form| (*form).into()).collect(),
    }
}

#[test]
fn your_words_are_saved_with_the_latest_entry_winning() {
    let (dir, library) = fresh_library("vocabulary");
    let saved = library
        .set_vocabulary(&[
            term("Priya", &["pria", "pre ya"]),
            term("iOS", &[]),
            term(" ", &["nothing"]),
            term("Pria", &[]),
            term("Priya", &["pree", "Pree"]),
            term("IOS", &[]),
            term("iPhone", &[]),
            term("Apple", &["iphone"]),
        ])
        .unwrap();
    let expected = vec![
        term("Pria", &[]),
        term("Priya", &["pre ya", "pree"]),
        term("IOS", &[]),
        term("Apple", &["iphone"]),
    ];
    assert_eq!(saved, expected);
    assert_eq!(Library::open(&dir).unwrap().vocabulary(), expected);
    let pipeline = TextPipeline::for_dictation(true, &saved, None);
    assert_eq!(
        pipeline.apply("Um, send it to pre ya today.").text,
        "Send it to Priya today."
    );
}

#[test]
fn a_damaged_word_list_is_kept_aside() {
    let (dir, library) = fresh_library("damaged-vocabulary");
    library.set_vocabulary(&[term("Priya", &[])]).unwrap();
    std::fs::write(dir.join("vocabulary.json"), "[{\"written\": ").unwrap();
    let reopened = Library::open(&dir).unwrap();
    assert!(reopened.vocabulary().is_empty());
    assert!(dir.join("vocabulary.damaged.json").exists());
}
