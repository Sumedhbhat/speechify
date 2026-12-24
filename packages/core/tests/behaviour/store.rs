mod recordings;

use rusqlite::Connection;
use speechify_core::context::{Category, Rule};
use speechify_core::format::Replacement;
use speechify_core::settings::{Retention, Settings};
use speechify_core::store::*;
use speechify_core::testing::dictation;

const NOW: Clock = Clock {
    now: 1_800_000_000,
    offset_min: 330,
};

#[test]
fn settings_and_rules_round_trip_and_survive_corruption() {
    let store = Store::memory();
    assert_eq!(store.settings(), Settings::default());
    let mut settings = Settings::default();
    settings.rewrite.model = "qwen3:4b".into();
    store.save_settings(&settings).unwrap();
    assert_eq!(store.settings(), settings);
    store.set("settings", "{broken").unwrap();
    assert_eq!(store.settings(), Settings::default());
    assert!(store.rules().is_empty());
    let rules = vec![Rule {
        pattern: "figma".into(),
        category: Category::Work,
    }];
    store.save_rules(&rules).unwrap();
    assert_eq!(store.rules(), rules);
    assert_eq!(store.get("missing"), None);
}

#[test]
fn opens_a_file_and_reports_a_bad_path() {
    let dir = speechify_core::testing::temp_dir("store");
    let path = dir.join("flow.db");
    Store::open(&path).unwrap().set("a", "b").unwrap();
    assert_eq!(Store::open(&path).unwrap().get("a").as_deref(), Some("b"));
    let old = dir.join("old.db");
    let conn = Connection::open(&old).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    assert!(add_column(&conn, "trace", "TEXT NOT NULL DEFAULT '[]'").is_ok());
    assert!(add_column(&conn, "trace", "TEXT NOT NULL DEFAULT '[]'").is_ok());
    assert!(add_column(&conn, "broken", "NOT A TYPE (").is_err());
    assert!(Store::open(&dir.join("missing/flow.db")).is_err());
}

#[test]
fn a_dictation_keeps_its_timing_trace() {
    use speechify_core::trace::{Detail, Span, Stage};
    let store = Store::memory();
    let trace = vec![
        Span {
            stage: Stage::Piece,
            at_ms: -2000,
            ms: 400,
            detail: Detail {
                chunk: Some(0),
                audio_ms: Some(3000),
                ..Detail::default()
            },
        },
        Span {
            stage: Stage::Paste,
            at_ms: 900,
            ms: 30,
            detail: Detail::default(),
        },
    ];
    let id = store
        .add_dictation(&Dictation {
            trace: trace.clone(),
            ..dictation("Hello", "Slack", 100)
        })
        .unwrap();
    assert_eq!(store.dictation(id).unwrap().trace, trace);
}

#[test]
fn dictations_that_never_reach_history_keep_their_trace() {
    use speechify_core::trace::{Span, Stage};
    let store = Store::memory();
    let trace = vec![Span {
        stage: Stage::Speech,
        at_ms: 3,
        ms: 200,
        ..Span::default()
    }];
    for (at, ending) in [Ending::Silent, Ending::Nothing, Ending::Failed, Ending::Cancelled]
        .into_iter()
        .enumerate()
    {
        store
            .add_attempt(&Attempt {
                created_at: 1_000 + at as i64 * 100_000,
                ending,
                error: format!("{ending:?}"),
                trace: trace.clone(),
                ..Attempt::default()
            })
            .unwrap();
    }
    let all = store.attempts(10).unwrap();
    let endings: Vec<Ending> = all.iter().map(|attempt| attempt.ending).collect();
    assert_eq!(
        endings,
        [Ending::Cancelled, Ending::Failed, Ending::Nothing, Ending::Silent]
    );
    assert_eq!((all[0].error.as_str(), &all[0].trace), ("Cancelled", &trace));
    assert_eq!(store.attempts(1).unwrap().len(), 1);
    let clock = Clock {
        now: 250_000,
        offset_min: 0,
    };
    store.prune_attempts(Retention::Keep, clock).unwrap();
    assert_eq!(store.attempts(10).unwrap().len(), 4);
    store.prune_attempts(Retention::Day, clock).unwrap();
    assert_eq!(store.attempts(10).unwrap().len(), 2);
    store.delete_dictations(None).unwrap();
    assert!(store.attempts(10).unwrap().is_empty());
    store.add_attempt(&Attempt::default()).unwrap();
    store.prune_attempts(Retention::Never, clock).unwrap();
    assert!(store.attempts(10).unwrap().is_empty());
}

#[test]
fn history_search_last_and_edits() {
    let store = Store::memory();
    let first = store.add_dictation(&dictation("Hello Asha", "Slack", 100)).unwrap();
    let mut second = dictation("Budget is 50% done", "Excel", 200);
    second.category = Category::Work;
    second.outcome = Outcome::Copied;
    let second_id = store.add_dictation(&second).unwrap();
    store
        .add_dictation(&Dictation {
            text: String::new(),
            outcome: Outcome::Cancelled,
            ..dictation("", "Slack", 300)
        })
        .unwrap();
    store
        .add_dictation(&Dictation {
            outcome: Outcome::Failed,
            ..dictation("x", "Mail", 250)
        })
        .unwrap();

    let all = store.history("", 10, 0).unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(all[0].outcome, Outcome::Failed);
    assert_eq!(all[2].category, Category::Work);
    assert_eq!(all[2].outcome, Outcome::Copied);
    assert_eq!(store.history("", 1, 1).unwrap()[0].outcome, Outcome::Cancelled);
    assert_eq!(store.history("asha", 10, 0).unwrap().len(), 1);
    assert_eq!(store.history("excel", 10, 0).unwrap().len(), 1);
    assert_eq!(store.history("50%", 10, 0).unwrap().len(), 1);
    assert_eq!(store.history("5_%", 10, 0).unwrap().len(), 0);
    assert_eq!(store.last().unwrap().text, "x");

    store.set_edited(first, "Hello Aisha").unwrap();
    assert_eq!(store.dictation(first).unwrap().edited.as_deref(), Some("Hello Aisha"));
    store.set_edited(first, "Hello Asha").unwrap();
    assert_eq!(store.dictation(first).unwrap().edited, None);
    store.set_flagged(first, true).unwrap();
    store.set_outcome(second_id, Outcome::Pasted).unwrap();
    assert!(store.dictation(first).unwrap().flagged);
    assert_eq!(store.dictation(second_id).unwrap().outcome, Outcome::Pasted);
    assert_eq!(store.dictation(999).unwrap_err(), "That dictation no longer exists");
    assert!(store.set_edited(999, "x").is_err());
    assert!(Store::memory().last().is_none());
}

#[test]
fn deleting_and_retention_return_audio_files() {
    let store = Store::memory();
    let old = store
        .add_dictation(&Dictation {
            audio: "old.wav".into(),
            ..dictation("old", "A", NOW.now - 90_000)
        })
        .unwrap();
    store
        .add_dictation(&Dictation {
            audio: "new.wav".into(),
            ..dictation("new", "A", NOW.now - 60)
        })
        .unwrap();
    store.add_dictation(&dictation("no audio", "A", NOW.now - 30)).unwrap();
    assert!(store.prune(Retention::Keep, NOW).unwrap().is_empty());
    assert_eq!(store.expired(Retention::Day, NOW).unwrap(), vec![old]);
    assert_eq!(store.prune(Retention::Day, NOW).unwrap(), vec!["old.wav"]);
    assert!(store.dictation(old).is_err());
    assert_eq!(store.delete_dictations(Some(&[old, 2])).unwrap(), vec!["new.wav"]);
    assert_eq!(store.all().unwrap().len(), 1);
    store
        .add_dictation(&Dictation {
            audio: "x.wav".into(),
            ..dictation("x", "A", NOW.now)
        })
        .unwrap();
    assert_eq!(store.prune(Retention::Never, NOW).unwrap(), vec!["x.wav"]);
    store
        .add_dictation(&Dictation {
            audio: "y.wav".into(),
            ..dictation("y", "A", NOW.now)
        })
        .unwrap();
    assert_eq!(store.delete_dictations(None).unwrap(), vec!["y.wav"]);
    assert!(store.all().unwrap().is_empty());
}

#[test]
fn dictionary_words_corrections_and_forgetting() {
    let store = Store::memory();
    assert!(store.add_word("", "Kubernetes", "manual", NOW).unwrap());
    assert!(store.add_word("Sumit Bat", "Sumedh Bhat", "manual", NOW).unwrap());
    assert!(!store.add_word("sumit bat", "Sumedh Bhat", "manual", NOW).unwrap());
    assert!(store.add_word("cube control", "kubectl", "teacher", NOW).unwrap());
    assert_eq!(store.add_word("", " ", "manual", NOW).unwrap_err(), "Enter a word");
    assert_eq!(
        store.add_word("same", "same", "manual", NOW).unwrap_err(),
        "The correction is the same as the original"
    );
    assert!(store
        .add_word("", &"x".repeat(61), "manual", NOW)
        .unwrap_err()
        .contains("60 characters"));

    let words = store.dictionary().unwrap();
    assert_eq!(
        words.iter().map(|w| w.term.as_str()).collect::<Vec<_>>(),
        vec!["kubectl", "Kubernetes", "Sumedh Bhat"]
    );
    assert_eq!(store.vocabulary(), vec!["kubectl", "Kubernetes", "Sumedh Bhat"]);

    store.remove_word(words[0].id).unwrap();
    store.remove_word(9999).unwrap();
    assert!(store.is_forgotten("Cube Control", "kubectl"));
    assert!(!store.add_word("cube control", "kubectl", "teacher", NOW).unwrap());
    assert!(store.add_word("cube control", "kubectl", "manual", NOW).unwrap());
    assert!(!store.is_forgotten("cube control", "kubectl"));
}

#[test]
fn snippets_validate_and_update() {
    let store = Store::memory();
    let id = store.save_snippet(None, " my address ", "221B Baker Street").unwrap();
    assert_eq!(
        store.save_snippet(None, "my address", "x").unwrap_err(),
        "There is already a snippet for \"my address\""
    );
    assert_eq!(
        store.save_snippet(None, "", "x").unwrap_err(),
        "A snippet needs both a phrase and its text"
    );
    assert!(store
        .save_snippet(None, &"p".repeat(61), "x")
        .unwrap_err()
        .contains("60"));
    assert!(store
        .save_snippet(None, "long", &"x".repeat(4001))
        .unwrap_err()
        .contains("4000"));
    assert_eq!(store.save_snippet(Some(id), "home address", "12 MG Road").unwrap(), id);
    let other = store
        .save_snippet(None, "calendar link", "https://cal.example/me")
        .unwrap();
    assert!(store.save_snippet(Some(other), "home address", "dup").is_err());
    assert_eq!(
        store.snippets().unwrap()[1],
        Snippet {
            id,
            trigger: "home address".into(),
            expansion: "12 MG Road".into(),
            hits: 0
        }
    );
    store.delete_snippet(id).unwrap();
    assert_eq!(store.snippets().unwrap().len(), 1);
}

#[test]
fn rules_combine_dictionary_and_snippets_and_count_hits() {
    let store = Store::memory();
    store.add_word("", "GitHub", "manual", NOW).unwrap();
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    store.save_snippet(None, "my email", "me@example.com").unwrap();
    let rules = store.replacement_rules();
    assert_eq!(
        rules.replacements,
        vec![
            Replacement::new("GitHub", "GitHub"),
            Replacement::new("sumit", "Sumedh"),
            Replacement::new("my email", "me@example.com")
        ]
    );
    store.record_hits(&rules, &[1, 2, 2, 7]).unwrap();
    assert_eq!(store.dictionary().unwrap()[1].hits, 1);
    assert_eq!(store.snippets().unwrap()[0].hits, 2);
}

#[test]
fn notes_are_newest_first() {
    let store = Store::memory();
    let a = store.save_note(None, "A", "first", NOW).unwrap();
    let b = store
        .save_note(
            None,
            "B",
            "second",
            Clock {
                now: NOW.now + 5,
                ..NOW
            },
        )
        .unwrap();
    assert_eq!(
        store.notes().unwrap().iter().map(|n| n.id).collect::<Vec<_>>(),
        vec![b, a]
    );
    store
        .save_note(
            Some(a),
            "A2",
            "edited",
            Clock {
                now: NOW.now + 9,
                ..NOW
            },
        )
        .unwrap();
    assert_eq!(store.notes().unwrap()[0].title, "A2");
    store.delete_note(b).unwrap();
    assert_eq!(store.notes().unwrap().len(), 1);
}

#[test]
fn suggestions_accumulate_then_resolve() {
    let store = Store::memory();
    assert_eq!(store.suggest("Sumit", "Sumedh", 1).unwrap(), 1);
    assert_eq!(store.suggest("sumit", "Sumedh", 2).unwrap(), 3);
    store.suggest("bat", "Bhat", 1).unwrap();
    let open = store.suggestions().unwrap();
    assert_eq!(
        open[0],
        Suggestion {
            id: open[0].id,
            heard: "sumit".into(),
            term: "Sumedh".into(),
            count: 3
        }
    );
    store.resolve_suggestion(open[0].id, true, "teacher", NOW).unwrap();
    store.resolve_suggestion(open[1].id, false, "teacher", NOW).unwrap();
    store.resolve_suggestion(999, true, "teacher", NOW).unwrap();
    assert!(store.suggestions().unwrap().is_empty());
    assert_eq!(store.dictionary().unwrap()[0].source, "teacher");
    assert_eq!(store.suggest("sumit", "Sumedh", 1).unwrap(), 0);
    assert_eq!(store.suggest("bat", "Bhat", 1).unwrap(), 0);
}

#[test]
fn reviews_and_examples() {
    let store = Store::memory();
    let with_audio = store
        .add_dictation(&Dictation {
            audio: "a.wav".into(),
            ..dictation("hello", "A", 1)
        })
        .unwrap();
    store.add_dictation(&dictation("no audio", "A", 2)).unwrap();
    store
        .add_dictation(&Dictation {
            audio: "c.wav".into(),
            outcome: Outcome::Cancelled,
            ..dictation("", "A", 3)
        })
        .unwrap();
    assert_eq!(
        store
            .pending_review(10)
            .unwrap()
            .iter()
            .map(|d| d.id)
            .collect::<Vec<_>>(),
        vec![with_audio]
    );
    store
        .save_review(with_audio, "hello there", "Hello there.", 0.5, NOW)
        .unwrap();
    let reviewed = store.dictation(with_audio).unwrap();
    assert_eq!(
        (
            reviewed.teacher_raw.as_deref(),
            reviewed.teacher_wer,
            reviewed.reviewed_at
        ),
        (Some("hello there"), Some(0.5), Some(NOW.now))
    );
    assert!(store.pending_review(10).unwrap().is_empty());

    store.add_example(Category::Email, "raw one", "Gold one.", NOW).unwrap();
    store.add_example(Category::Work, "raw two", "Gold two.", NOW).unwrap();
    store
        .add_example(Category::Email, "raw one", "Gold one, revised.", NOW)
        .unwrap();
    assert_eq!(
        store.examples(Category::Work, 1),
        vec![("raw two".into(), "Gold two.".into())]
    );
    assert_eq!(store.examples(Category::Email, 5)[0].1, "Gold one, revised.");
    for i in 0..205 {
        store
            .add_example(Category::Other, &format!("raw {i}"), "gold", NOW)
            .unwrap();
    }
    assert_eq!(store.examples(Category::Other, 500).len(), 200);
}

#[test]
fn accept_normalizes_the_suggestion_key() {
    let store = Store::memory();
    store.suggest(" Sumit ", "Sumedh", 1).unwrap();
    store.accept(" Sumit ", "Sumedh", "manual", NOW).unwrap();
    assert!(store.suggestions().unwrap().is_empty());
    assert_eq!(store.dictionary().unwrap()[0].heard, "sumit");
}

#[test]
fn history_search_treats_backslashes_and_wildcards_literally() {
    let store = Store::memory();
    store
        .add_dictation(&dictation(r"C:\work\50%_done", "Notes", 1))
        .unwrap();
    store.add_dictation(&dictation("C:work50abcXdone", "Notes", 2)).unwrap();
    for search in [r"C:\work", r"\50%_", r"\", "%", "_"] {
        let rows = store.history(search, 10, 0).unwrap();
        assert_eq!(rows.len(), 1, "{search}");
        assert_eq!(rows[0].text, r"C:\work\50%_done");
    }
}

#[test]
fn failed_bulk_delete_rolls_back_and_preserves_audio_references() {
    let store = Store::memory();
    let first = store
        .add_dictation(&Dictation {
            audio: "a.wav".into(),
            ..dictation("a", "Notes", 1)
        })
        .unwrap();
    let second = store
        .add_dictation(&Dictation {
            audio: "b.wav".into(),
            ..dictation("b", "Notes", 2)
        })
        .unwrap();
    store.connection().execute_batch("CREATE TRIGGER fail_delete BEFORE DELETE ON dictations WHEN OLD.text = 'b' BEGIN SELECT RAISE(ABORT, 'blocked'); END;").unwrap();
    assert!(store
        .delete_dictations(Some(&[first, second]))
        .unwrap_err()
        .contains("blocked"));
    assert_eq!(store.all().unwrap().len(), 2);
    assert_eq!(store.dictation(first).unwrap().audio, "a.wav");
    store.connection().execute_batch("DROP TRIGGER fail_delete").unwrap();
    assert_eq!(store.delete_dictations(None).unwrap(), vec!["a.wav", "b.wav"]);
    assert!(store.all().unwrap().is_empty());
}

#[test]
fn step_records_load_only_for_one_dictation() {
    let store = Store::memory();
    let step = speechify_core::trace::StepSpan {
        stage: "text".into(),
        step: "fillers".into(),
        at_ms: 3,
        us: 40,
        changed: true,
        before: "um hello".into(),
        after: "hello".into(),
    };
    let id = store
        .add_dictation(&Dictation {
            steps: vec![step.clone()],
            ..dictation("hello", "Slack", 100)
        })
        .unwrap();
    assert!(store.history("", 10, 0).unwrap()[0].steps.is_empty());
    assert!(store.dictation(id).unwrap().steps.is_empty());
    assert_eq!(store.steps(id).unwrap(), vec![step]);
    assert!(store.steps(id + 1).is_err());
    let json = serde_json::to_value(store.dictation(id).unwrap()).unwrap();
    assert!(json.get("steps").is_none());
}
