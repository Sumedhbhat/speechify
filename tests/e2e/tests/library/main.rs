use speechify_core::{Kept, Key, Library, Settings, Term, TextPipeline};
use std::path::PathBuf;

fn fresh_library(name: &str) -> (PathBuf, Library) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let library = Library::open(&dir).unwrap();
    (dir, library)
}

fn kept<'a>(text: &'a str, raw: &'a str) -> Kept<'a> {
    Kept {
        text,
        raw,
        model: "test-model",
        ms: 1000,
    }
}

#[test]
fn finished_dictations_are_kept_newest_first_with_what_was_heard_and_a_lossless_recording() {
    let (dir, library) = fresh_library("history");
    library.record(&kept("First note.", "first note"), false).unwrap();
    let tone: Vec<f32> = (0..16_000).map(|at| (at as f32 / 7.0).sin() * 0.5).collect();
    let second = library
        .record(&kept("Second note has four words.", "second note has four words"), true)
        .unwrap();
    library.keep_recording(&second, &tone).unwrap();
    let history = library.history(10).unwrap();
    let texts: Vec<&str> = history.iter().map(|entry| entry.text.as_str()).collect();
    assert_eq!(texts, ["Second note has four words.", "First note."]);
    assert_eq!(history[0].words, 5);
    let lines: Vec<serde_json::Value> = std::fs::read_to_string(dir.join("history.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines[1]["raw"], "second note has four words");
    assert_eq!(lines[1]["model"], "test-model");
    assert!(lines[0].get("audio").is_none(), "no recording, no file");
    let file = dir.join("recordings").join(lines[1]["audio"].as_str().unwrap());
    let mut reader = claxon::FlacReader::open(file).unwrap();
    assert_eq!(reader.streaminfo().sample_rate, 16_000);
    let decoded: Vec<i32> = reader.samples().map(Result::unwrap).collect();
    let expected: Vec<i32> = tone.iter().map(|sample| (sample * 32767.0).round() as i32).collect();
    assert_eq!(decoded, expected, "the recording is kept sample for sample");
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
    library
        .record(&kept("Before the crash.", "before the crash"), false)
        .unwrap();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(dir.join("history.jsonl"))
        .unwrap();
    std::io::Write::write_all(&mut file, b"{\"text\":\"cut of\xff").unwrap();
    let reopened = Library::open(&dir).unwrap();
    reopened
        .record(&kept("After the crash.", "after the crash"), false)
        .unwrap();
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

fn device_table(dir: &std::path::Path, device: &str, entries: &str) {
    std::fs::create_dir_all(dir.join("learned")).unwrap();
    let table = format!("{{\"version\": 1, \"device\": \"{device}\", \"entries\": [{entries}]}}");
    std::fs::write(dir.join("learned").join(format!("{device}.json")), table).unwrap();
}

#[test]
fn learned_words_from_every_device_apply_only_when_turned_on_and_your_words_still_win() {
    let (dir, library) = fresh_library("learned");
    device_table(
        &dir,
        "laptop",
        r#"{"heard": "cooper netties", "written": "Kubernetes", "at": 10},
           {"heard": "type script", "written": "TypeScript", "at": 10},
           {"heard": "pre ya", "written": "Priya", "at": 10},
           {"heard": "", "written": "GraphQL", "at": 10}"#,
    );
    device_table(
        &dir,
        "desktop",
        r#"{"heard": "cooper netties", "written": "K8s", "at": 20},
           {"heard": "type script", "written": "TypeScript", "at": 30, "removed": true}"#,
    );
    std::fs::write(dir.join("learned").join("broken.json"), "{\"entries\": [").unwrap();
    library.set_vocabulary(&[term("Pria", &["pre ya"])]).unwrap();
    let said = "Ask pre ya about cooper netties, type script and graphql.";
    let dictated = |learned_words| {
        let settings = Settings {
            learned_words,
            ..Settings::default()
        };
        TextPipeline::for_dictation(true, &library.words(&settings), None)
            .apply(said)
            .text
    };
    assert_eq!(
        dictated(false),
        "Ask Pria about cooper netties, type script and graphql."
    );
    assert_eq!(dictated(true), "Ask Pria about K8s, type script and GraphQL.");
}
