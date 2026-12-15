use speechify_core::{Event, Feedback, Library, Remembering, Settings, TextPipeline, Word};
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
    assert_eq!(TextPipeline::for_settings(&reopened.settings(), &[]).apply(raw), raw);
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

#[test]
fn vocabulary_is_saved_and_applied_after_the_rules() {
    let (dir, library) = fresh_library("vocabulary");
    let words = vec![Word {
        written: "Priya".into(),
        heard: vec!["pria".into(), "pre ya".into()],
    }];
    library.set_vocabulary(words.clone()).unwrap();
    let reopened = Library::open(&dir).unwrap();
    assert_eq!(reopened.vocabulary(), words);
    let pipeline = TextPipeline::for_settings(&reopened.settings(), &reopened.vocabulary());
    assert_eq!(
        pipeline.apply("Um, send it to pre ya today."),
        "Send it to Priya today."
    );
}
