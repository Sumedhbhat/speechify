use speechify_core::asr::Fixed;
use speechify_core::audio::tone;
use speechify_core::context::Category;
use speechify_core::context::Target;
use speechify_core::format::Replacement;
use speechify_core::learn::corrections;
use speechify_core::llm::Scripted;
use speechify_core::settings::Settings;
use speechify_core::store::{Clock, Dictation, Store};
use speechify_core::teacher::*;
use speechify_core::testing::dictation;
use speechify_core::Result;

const NOW: Clock = Clock {
    now: 1_800_000_000,
    offset_min: 330,
};

fn recorded(store: &Store, raw: &str, text: &str, audio: &str) -> i64 {
    store
        .add_dictation(&Dictation {
            raw: raw.into(),
            audio: audio.into(),
            category: Category::Work,
            ..dictation(text, "Slack", NOW.now - 100)
        })
        .unwrap()
}

fn loader(name: &str) -> Result<Vec<f32>> {
    if name == "missing.wav" {
        Err("gone".into())
    } else {
        Ok(tone(1000, 0.3))
    }
}

#[test]
fn recurring_mistakes_become_dictionary_corrections() {
    let store = Store::memory();
    let settings = Settings::default();
    let first = recorded(
        &store,
        "ask sumit bat about the launch plan",
        "Ask sumit bat about the launch plan.",
        "a.wav",
    );
    recorded(
        &store,
        "tell sumit bat that it shipped today",
        "Tell sumit bat that it shipped today.",
        "b.wav",
    );
    recorded(&store, "lost", "Lost.", "missing.wav");
    let mut teacher = Fixed::new(&[
        "Ask Sumedh Bhat about the launch plan.",
        "Tell Sumedh Bhat that it shipped today.",
    ]);
    let report = review(&store, &settings, &mut teacher, None, &loader, NOW, &|| true).unwrap();
    assert_eq!(
        (report.reviewed, report.skipped, report.pending, report.examples),
        (2, 1, 1, 2)
    );
    assert_eq!(report.learned, vec![Replacement::new("sumit bat", "Sumedh Bhat")]);
    assert!((report.average_wer.unwrap() - 2.0 / 7.0).abs() < 1e-9);
    let word = &store.dictionary().unwrap()[0];
    assert_eq!(
        (word.heard.as_str(), word.term.as_str(), word.source.as_str()),
        ("sumit bat", "Sumedh Bhat", "teacher")
    );
    let reviewed = store.dictation(first).unwrap();
    assert_eq!(
        reviewed.teacher_text.as_deref(),
        Some("Ask Sumedh Bhat about the launch plan.")
    );
    assert_eq!(reviewed.teacher_wer, Some(2.0 / 7.0));
    assert_eq!(store.examples(Category::Work, 5).len(), 2);
    let again = review(&store, &settings, &mut Fixed::new(&[]), None, &loader, NOW, &|| true).unwrap();
    assert_eq!(again, Report::default());
}

#[test]
fn the_teacher_model_writes_the_ideal_text_and_user_edits_outrank_it() {
    let store = Store::memory();
    let settings = Settings {
        auto_learn: false,
        ..Settings::default()
    };
    let plain = recorded(&store, "um lets meet friday", "Lets meet friday.", "a.wav");
    let edited = recorded(&store, "call asha", "Call asha.", "b.wav");
    store.set_edited(edited, "Call Aasha now.").unwrap();
    let command = store
        .add_dictation(&Dictation {
            command: true,
            audio: "c.wav".into(),
            ..dictation("Shorter text", "Notes", NOW.now)
        })
        .unwrap();
    let mut teacher = Fixed::new(&["Um, let's meet Friday.", "Call Asha.", "make it shorter"]);
    let llm = Scripted::new(vec![Ok("Let's meet Friday.".into()), Ok("Call Asha.".into())]);
    let report = review(&store, &settings, &mut teacher, Some(&llm), &loader, NOW, &|| true).unwrap();
    assert_eq!((report.reviewed, report.examples), (3, 2));
    assert!(report.learned.is_empty());
    assert_eq!(
        store.dictation(plain).unwrap().teacher_text.as_deref(),
        Some("Let's meet Friday.")
    );
    assert_eq!(store.dictation(command).unwrap().teacher_text.as_deref(), Some(""));
    let examples = store.examples(Category::Work, 5);
    assert!(examples.contains(&("call asha".into(), "Call Aasha now.".into())));
    assert!(examples.contains(&("um lets meet friday".into(), "Let's meet Friday.".into())));
    assert!(store.dictionary().unwrap().is_empty());
    assert!(!store.suggestions().unwrap().is_empty());
}

#[test]
fn unrelated_transcripts_and_invented_ideals_never_teach_examples() {
    let store = Store::memory();
    recorded(&store, "They're the same.", "They're the same.", "a.wav");
    recorded(
        &store,
        "I stay in a warm place so during summer uh",
        "I stay in a warm place so during summer.",
        "b.wav",
    );
    recorded(
        &store,
        "Please call Priya about the report tomorrow",
        "Please call Priya about the report tomorrow.",
        "c.wav",
    );
    let edited = recorded(&store, "They're the same.", "They're the same.", "d.wav");
    store
        .set_edited(edited, "My own unrelated replacement is trusted.")
        .unwrap();
    let mut asr = Fixed::new(&[
        "Participant Bata Redo and Podd contenido is an extreme I want to miss that",
        "I stay in a warm place so during summer uh",
        "Please call Priya about the report tomorrow",
        "A completely different sentence with many invented words",
    ]);
    let llm = Scripted::new(vec![
        Ok("Participant Bata Redo and Podd contenido is an extreme I want to miss that".into()),
        Ok("I stay in a warm place so during summer uh: 1. Warm Place.".into()),
        Ok("Priya.".into()),
        Ok("A completely different sentence with many invented words".into()),
    ]);
    let report = review(
        &store,
        &Settings::default(),
        &mut asr,
        Some(&llm),
        &loader,
        NOW,
        &|| true,
    )
    .unwrap();
    assert_eq!(report.examples, 1);
    assert_eq!(
        store.examples(Category::Work, 10)[0].1,
        "My own unrelated replacement is trusted."
    );
    assert!(!store.vocabulary().iter().any(|term| term == "Bata"));
    assert!(store.suggestions().unwrap().is_empty());
}

#[test]
fn short_unrelated_ideals_are_not_worked_examples() {
    let store = Store::memory();
    recorded(&store, "bring files tomorrow", "Bring files tomorrow.", "a.wav");
    let llm = Scripted::new(vec![Ok("Delicious food awaits.".into())]);
    let report = review(
        &store,
        &Settings::default(),
        &mut Fixed::new(&["bring files tomorrow"]),
        Some(&llm),
        &loader,
        NOW,
        &|| true,
    )
    .unwrap();
    assert_eq!(report.examples, 0);
    assert!(store.examples(Category::Work, 1).is_empty());
}

#[test]
fn legitimate_spoken_enumerations_can_teach_list_examples() {
    let store = Store::memory();
    let raw = "First, check the invoice. Second, pay the supplier.";
    recorded(&store, raw, raw, "a.wav");
    let mut asr = Fixed::new(&[raw]);
    let llm = Scripted::new(vec![Ok("1. Check the invoice\n2. Pay the supplier".into())]);
    let report = review(
        &store,
        &Settings::default(),
        &mut asr,
        Some(&llm),
        &loader,
        NOW,
        &|| true,
    )
    .unwrap();
    assert_eq!(report.examples, 1);
    assert_eq!(
        store.examples(Category::Work, 1)[0].1,
        "1. Check the invoice\n2. Pay the supplier"
    );
}

#[test]
fn shared_names_supply_vocabulary_and_corroborate_a_first_mishearing() {
    let store = Store::memory();
    recorded(
        &store,
        "Please ask Kher about the report",
        "Please ask Kher about the report.",
        "a.wav",
    );
    recorded(
        &store,
        "Please ask Kerr about the report",
        "Please ask Kerr about the report.",
        "b.wav",
    );
    recorded(
        &store,
        "Please check the shorts before delivery",
        "Please check the shorts before delivery.",
        "c.wav",
    );
    let mut asr = Fixed::new(&[
        "Please ask Kher about the report",
        "Please ask Kher about the report",
        "Please check the Shorts before delivery",
    ]);
    let report = review(&store, &Settings::default(), &mut asr, None, &loader, NOW, &|| true).unwrap();
    assert_eq!(report.learned, vec![Replacement::new("kerr", "Kher")]);
    assert!(store.vocabulary().contains(&"Kher".into()));
    assert_eq!(
        store
            .dictionary()
            .unwrap()
            .iter()
            .filter(|word| word.heard == "kerr")
            .count(),
        1
    );
    let ordinary = "we wear shorts in may and call the next line of products new";
    let s = Settings::default();
    let compose = |store: &Store| {
        speechify_core::pipeline::compose(ordinary, &Target::default(), Category::Work, &s, store, None)
            .unwrap()
            .text
    };
    assert_eq!(compose(&store).to_lowercase(), compose(&Store::memory()).to_lowercase());
    let word = store
        .dictionary()
        .unwrap()
        .into_iter()
        .find(|word| word.heard.is_empty() && word.term == "Kher")
        .unwrap();
    store.remove_word(word.id).unwrap();
    recorded(
        &store,
        "Please ask Kher about the report",
        "Please ask Kher about the report.",
        "d.wav",
    );
    review(
        &store,
        &s,
        &mut Fixed::new(&["Please ask Kher about the report"]),
        None,
        &loader,
        NOW,
        &|| true,
    )
    .unwrap();
    assert!(!store
        .dictionary()
        .unwrap()
        .iter()
        .any(|word| word.heard.is_empty() && word.term == "Kher"));
}

#[test]
fn silent_history_is_skipped_without_calling_the_teacher() {
    let store = Store::memory();
    recorded(&store, "old words", "Old words.", "silent.wav");
    let mut asr = Fixed::new(&[]);
    let report = review(
        &store,
        &Settings::default(),
        &mut asr,
        None,
        &|_| Ok(vec![0.0; 16000]),
        NOW,
        &|| true,
    )
    .unwrap();
    assert_eq!((report.skipped, report.reviewed), (1, 0));
    assert!(asr.heard.is_empty());
    assert!(store.pending_review(1).unwrap().is_empty());
}

#[test]
fn stops_when_asked_and_reports_engine_failures() {
    let store = Store::memory();
    recorded(&store, "one", "One.", "a.wav");
    let settings = Settings::default();
    let stopped = review(&store, &settings, &mut Fixed::new(&[]), None, &loader, NOW, &|| false).unwrap();
    assert_eq!(stopped.reviewed, 0);
    assert_eq!(stopped.average_wer, None);
    let mut broken = Fixed {
        answers: vec![Err("out of memory".into())],
        ..Fixed::new(&[])
    };
    assert_eq!(
        review(&store, &settings, &mut broken, None, &loader, NOW, &|| true).unwrap_err(),
        "out of memory"
    );
}

fn heard_with(store: &Store, raw: &str, text: &str, sure: &[(&str, f32)]) -> i64 {
    let heard = raw
        .split_whitespace()
        .map(|word| speechify_core::asr::Heard {
            word: word.into(),
            p: sure.iter().find(|(w, _)| *w == word).map_or(0.98, |(_, p)| *p),
        })
        .collect();
    store
        .add_dictation(&Dictation {
            raw: raw.into(),
            heard,
            category: Category::Work,
            ..dictation(text, "Slack", NOW.now)
        })
        .unwrap()
}

#[test]
fn a_hand_fix_of_a_name_the_recogniser_was_unsure_of_is_learned_at_once() {
    let store = Store::memory();
    let settings = Settings::default();
    let id = heard_with(
        &store,
        "ask sumit bat about it",
        "Ask sumit bat about it.",
        &[("sumit", 0.41), ("bat", 0.55)],
    );
    let learned = learn_from_edit(&store, &settings, id, "Ask Sumedh Bhat about it.", NOW).unwrap();
    assert_eq!(learned, vec![Replacement::new("sumit bat", "Sumedh Bhat")]);
    assert_eq!(store.dictionary().unwrap()[0].source, "edit");
    assert_eq!(store.examples(Category::Work, 1)[0].1, "Ask Sumedh Bhat about it.");
}

#[test]
fn ordinary_words_are_only_suggested_however_unsure_the_recogniser_was() {
    let store = Store::memory();
    let settings = Settings::default();
    for (raw, text, edit) in [
        (
            "deploy with cube control tonight",
            "Deploy with cube control tonight.",
            "Deploy with kubectl tonight.",
        ),
        (
            "deploy with cube control tonight",
            "Deploy with cube control tonight.",
            "Deploy with kubectl tonight.",
        ),
        (
            "please increase the volume now",
            "Please increase the volume now.",
            "Please decrease the volume now.",
        ),
    ] {
        let id = heard_with(&store, raw, text, &[("cube", 0.3), ("control", 0.3), ("increase", 0.2)]);
        assert!(learn_from_edit(&store, &settings, id, edit, NOW).unwrap().is_empty());
    }
    assert!(store.dictionary().unwrap().is_empty());
    let waiting: Vec<(String, String, u32)> = store
        .suggestions()
        .unwrap()
        .into_iter()
        .map(|s| (s.heard, s.term, s.count))
        .collect();
    assert_eq!(
        waiting,
        [
            ("cube control".into(), "kubectl".into(), 2),
            ("increase".into(), "decrease".into(), 1)
        ]
    );
}

#[test]
fn a_hand_fix_of_confident_words_must_come_up_twice() {
    let store = Store::memory();
    let settings = Settings::default();
    let first = heard_with(&store, "ask sumit bat today", "Ask sumit bat today.", &[]);
    assert!(learn_from_edit(&store, &settings, first, "Ask Sumedh Bhat today.", NOW)
        .unwrap()
        .is_empty());
    assert_eq!(store.suggestions().unwrap()[0].count, 1);
    assert!(store.dictionary().unwrap().is_empty());
    let second = recorded(
        &store,
        "tell sumit bat it shipped",
        "Tell sumit bat it shipped.",
        "b.wav",
    );
    let learned = learn_from_edit(&store, &settings, second, "Tell Sumedh Bhat it shipped.", NOW).unwrap();
    assert_eq!(learned, vec![Replacement::new("sumit bat", "Sumedh Bhat")]);
}

#[test]
fn an_edit_that_changes_the_meaning_is_never_learned() {
    let store = Store::memory();
    let settings = Settings::default();
    let unsure = [("open", 0.3), ("three", 0.3)];
    for (raw, text, edit) in [
        ("open the file now", "Open the file now.", "Close the file now."),
        ("open the file now", "Open the file now.", "Close the file now."),
        ("order three boxes", "Order three boxes.", "Order two boxes."),
    ] {
        let id = heard_with(&store, raw, text, &unsure);
        assert!(learn_from_edit(&store, &settings, id, edit, NOW).unwrap().is_empty());
    }
    assert!(store.dictionary().unwrap().is_empty() && store.suggestions().unwrap().is_empty());
    assert_eq!(store.examples(Category::Work, 9).len(), 2);
}

#[test]
fn edits_teach_nothing_when_learning_is_off_or_the_text_is_unchanged() {
    let store = Store::memory();
    let settings = Settings {
        auto_learn: false,
        ..Settings::default()
    };
    let other = heard_with(&store, "ping vikram soon", "Ping vikram soon.", &[("vikram", 0.2)]);
    assert!(learn_from_edit(&store, &settings, other, "Ping Vikraam soon.", NOW)
        .unwrap()
        .is_empty());
    assert!(store.dictionary().unwrap().is_empty());
    let third = recorded(&store, "all good", "All good.", "c.wav");
    learn_from_edit(&store, &settings, third, "All good!", NOW).unwrap();
    assert_eq!(store.examples(Category::Work, 9).len(), 1);
    assert!(learn_from_edit(&store, &settings, 999, "x", NOW).is_err());
}

#[test]
fn runs_once_a_night_after_the_set_hour() {
    let settings = Settings::default();
    let midnight_ist = 20_467 * 86_400 - 330 * 60;
    let at = |hour: i64| Clock {
        now: midnight_ist + hour * 3600,
        offset_min: 330,
    };
    assert!(!due(&settings, None, at(1)));
    assert!(due(&settings, None, at(2)));
    assert!(due(&settings, Some(at(3).now - 86_400), at(3)));
    assert!(!due(&settings, Some(at(2).now), at(5)));
    let mut off = settings.clone();
    off.teacher.enabled = false;
    assert!(!due(&off, None, at(3)));
}

#[test]
fn exports_reviewed_dictations_as_json_lines() {
    let reviewed = Dictation {
        audio: "a.wav".into(),
        teacher_raw: Some("Hello Asha".into()),
        teacher_text: Some("Hello Asha.".into()),
        ..dictation("Hello asha", "Slack", 1)
    };
    let edited = Dictation {
        edited: Some("Hello Aasha.".into()),
        ..reviewed.clone()
    };
    let unreviewed = Dictation {
        audio: "b.wav".into(),
        ..dictation("x", "A", 2)
    };
    let no_audio = Dictation {
        audio: String::new(),
        ..reviewed.clone()
    };
    let out = export(&[reviewed, edited, unreviewed, no_audio]);
    let lines: Vec<serde_json::Value> = out.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["ideal"], "Hello Asha.");
    assert_eq!(lines[0]["corrected_by_user"], false);
    assert_eq!(lines[1]["ideal"], "Hello Aasha.");
    assert_eq!(lines[1]["heard"], "hello asha");
    assert_eq!(lines[1]["category"], "other");
}

#[test]
fn command_output_edits_never_teach_recognition_or_cleanup() {
    let store = Store::memory();
    let id = store
        .add_dictation(&Dictation {
            raw: "make it shorter".into(),
            command: true,
            audio: "a.wav".into(),
            ..dictation("Deploy kubectl tonight please", "Notes", NOW.now)
        })
        .unwrap();
    assert!(
        learn_from_edit(&store, &Settings::default(), id, "Deploy Docker tonight please", NOW)
            .unwrap()
            .is_empty()
    );
    assert!(store.dictionary().unwrap().is_empty());
    assert!(store.suggestions().unwrap().is_empty());
    assert!(store.examples(Category::Other, 5).is_empty());
    let report = review(
        &store,
        &Settings::default(),
        &mut Fixed::new(&["make it shorter"]),
        None,
        &loader,
        NOW,
        &|| true,
    )
    .unwrap();
    assert_eq!(report.examples, 0);
    assert!(store.examples(Category::Other, 5).is_empty());
    let exported: serde_json::Value = serde_json::from_str(export(&store.all().unwrap()).trim()).unwrap();
    assert_eq!(exported["command"], true);
    assert!(exported["ideal"].is_null());
    assert_eq!(exported["teacher_heard"], "make it shorter");
}

#[test]
fn clearing_an_edit_removes_its_example_and_preserves_another_edit() {
    let store = Store::memory();
    let settings = Settings {
        auto_learn: false,
        ..Settings::default()
    };
    let a = recorded(&store, "call asha", "Call asha.", "a.wav");
    let b = recorded(&store, "call asha", "Call asha.", "b.wav");
    learn_from_edit(&store, &settings, a, "Call Aasha now.", NOW).unwrap();
    learn_from_edit(&store, &settings, b, "Call Asha later.", NOW).unwrap();
    learn_from_edit(&store, &settings, b, "Call asha.", NOW).unwrap();
    assert_eq!(
        store.examples(Category::Work, 5),
        vec![("call asha".into(), "Call Aasha now.".into())]
    );
    learn_from_edit(&store, &settings, a, "", NOW).unwrap();
    assert!(store.examples(Category::Work, 5).is_empty());
    assert!(store.dictation(a).unwrap().edited.is_none());
}

#[test]
fn overlong_corrections_do_not_create_unacceptable_suggestions() {
    let store = Store::memory();
    let from = ["a".repeat(30), "b".repeat(30), "c".repeat(30)].join(" ");
    let to = ["d".repeat(30), "e".repeat(30), "f".repeat(30)].join(" ");
    for (from, to) in [
        (from.as_str(), "Zephyr"),
        ("Zephyr", to.as_str()),
        (from.as_str(), to.as_str()),
    ] {
        let raw = format!("please ask the team about {from} today");
        let edited = format!("please ask the team about {to} today");
        assert_eq!(corrections(&raw, &edited).len(), 1);
        let id = recorded(&store, &raw, &raw, "a.wav");
        assert!(learn_from_edit(&store, &Settings::default(), id, &edited, NOW)
            .unwrap()
            .is_empty());
        assert!(store.suggestions().unwrap().is_empty());
        assert!(store.dictionary().unwrap().is_empty());
        assert_eq!(store.dictation(id).unwrap().edited.as_deref(), Some(edited.as_str()));
    }
}

#[test]
fn nightly_review_uses_its_own_steps_and_keeps_spoken_commands_as_words() {
    let store = Store::memory();
    let settings = Settings {
        press_enter: true,
        ..Settings::default()
    };
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    let raw = "um tell sumit the color is fine press enter";
    let id = recorded(&store, raw, "Tell Sumedh the colour is fine.", "a.wav");
    let mut teacher = Fixed::detecting(&[raw]);
    let (_, trace) =
        crate::trace::traced(|| review(&store, &settings, &mut teacher, None, &loader, NOW, &|| true).unwrap());
    let steps = trace.steps();
    let names: Vec<_> = steps.iter().map(|step| step.step.as_str()).collect();
    assert_eq!(
        names,
        [
            "speech",
            "restart",
            "collapse",
            "fillers",
            "backtrack",
            "spoken",
            "numbers",
            "lists",
            "language_model",
            "regroup",
            "spelling",
            "replacements",
            "tidy",
            "style"
        ]
    );
    assert_eq!(
        store.dictation(id).unwrap().teacher_text.as_deref(),
        Some("Tell Sumedh the colour is fine press enter.")
    );
    assert_eq!(store.dictionary().unwrap()[0].hits, 1);
}
