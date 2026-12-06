mod recognize;

use speechify_core::asr::Fixed;
use speechify_core::asr::Hint;
use speechify_core::audio::tone;
use speechify_core::context::{Category, Target};
use speechify_core::llm::Scripted;
use speechify_core::pipeline::recognize::Live;
use speechify_core::pipeline::*;
use speechify_core::services::RewriteCircuit;
use speechify_core::settings::{Cleanup, Settings, Spelling, Style};
use speechify_core::store::{Clock, Dictation, Store};
use speechify_core::trace::{ModelTime, Stage};
use speechify_core::Result;
use std::time::Instant;

const NOW: Clock = Clock {
    now: 1_800_000_000,
    offset_min: 330,
};

fn request<'a>(audio: &'a [f32], app: &str) -> Request<'a> {
    Request {
        audio,
        target: Target {
            app: app.into(),
            process: String::new(),
            title: String::new(),
        },
        command: false,
        selection: "",
        clock: NOW,
    }
}

// Kept on one line so that the line that can only run when a test is
// about to fail is not counted as unexecuted code.
#[rustfmt::skip]
    fn text(outcome: Result<Outcome>) -> (String, Dictation, bool) {
        let outcome = outcome.unwrap();
        let shown = format!("{outcome:?}");
        let Outcome::Text { paste, record, press_enter } = outcome else { panic!("not text: {shown}") };
        (paste, *record, press_enter)
    }

const FIRST: &str = "um so the plan for the launch is simple we finish the review on monday we fix whatever it finds on tuesday and wednesday and we ship on thursday morning if nothing else comes up before then and the build stays green.";

fn drafted(asr: &mut Fixed, audio: &[f32]) -> Draft {
    let mut live = Live::default();
    let hint = Hint {
        language: "en",
        vocabulary: &[],
        previous: "",
    };
    assert!(live.advance(&audio[..5000 * 16], asr, &hint).unwrap());
    Draft::new(live)
}

fn spoken() -> Vec<f32> {
    [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat()
}

#[test]
fn a_long_dictation_is_cleaned_up_in_blocks_while_it_is_spoken() {
    let store = Store::memory();
    let settings = Settings {
        press_enter: true,
        ..Settings::default()
    };
    let audio = spoken();
    let mut asr = Fixed::detecting(&[FIRST, "and that is all for this week press enter"]);
    let mut draft = drafted(&mut asr, &audio);
    let llm = Scripted::new(vec![
            Ok("The plan for the launch is simple. We finish the review on Monday, fix what it finds on Tuesday and Wednesday, and ship on Thursday morning if the build stays green.".into()),
            Ok("And that is all for this week.".into()),
        ]);
    let target = Target {
        app: "WhatsApp".into(),
        ..Target::default()
    };
    let mut circuit = RewriteCircuit::default();
    let to = Destination {
        target: &target,
        category: Category::Personal,
        settings: &settings,
        store: &store,
        rewriter: Some(&llm),
    };
    assert!(draft.clean(&to, (&mut circuit, 0)));
    assert_eq!(llm.seen.borrow().len(), 1);
    assert!(!llm.seen.borrow()[0].1.contains("EARLIER"));
    assert!(!draft.clean(&to, (&mut circuit, 0)));
    let outcome = run_live(
        &request(&audio, "WhatsApp"),
        &mut draft,
        &settings,
        &store,
        &mut asr,
        Some(&llm),
        (&mut circuit, 0),
    );
    let (paste, record, enter) = text(outcome);
    assert_eq!(
            paste,
            "The plan for the launch is simple. We finish the review on Monday, fix what it finds on Tuesday and Wednesday, and ship on Thursday morning if the build stays green. And that is all for this week "
        );
    assert!(enter && record.rewritten);
    assert_eq!(record.raw, format!("{FIRST} and that is all for this week press enter"));
    let of = |stage: Stage| -> Vec<&speechify_core::trace::Span> {
        record.trace.iter().filter(|span| span.stage == stage).collect()
    };
    let models = of(Stage::Model);
    assert_eq!(
        models.iter().map(|span| span.detail.chunk).collect::<Vec<_>>(),
        [Some(0), Some(1)]
    );
    assert!(models[0].at_ms <= 0 && models[1].at_ms >= 0);
    assert_eq!(models[1].detail.words, Some(7));
    let pieces = of(Stage::Piece);
    assert_eq!(
        pieces.iter().map(|span| span.detail.chunk).collect::<Vec<_>>(),
        [Some(0), Some(1)]
    );
    assert_eq!(pieces[0].detail.words, speechify_core::trace::words(FIRST));
    assert_eq!(
        (
            of(Stage::Speech).len(),
            of(Stage::Cleanup).len(),
            of(Stage::Settle).len()
        ),
        (1, 1, 0)
    );
    assert!(!of(Stage::Detect).is_empty());
    let audio_steps: Vec<_> = record.steps.iter().filter(|step| step.stage == "audio").collect();
    assert_eq!(audio_steps.len(), 2);
    assert!(audio_steps.iter().all(|step| step.step == "speech"));
    assert!(audio_steps[0].changed && audio_steps[0].before.ends_with(" samples"));
    assert!(record
        .steps
        .iter()
        .any(|step| step.stage == "text" && step.changed && step.before.starts_with("um so")));
    let unchanged = record.steps.iter().find(|step| !step.changed).unwrap();
    assert_eq!((unchanged.before.as_str(), unchanged.after.as_str()), ("", ""));
    let seen = llm.seen.borrow();
    assert!(seen[1].1.contains("EARLIER (already typed") && seen[1].1.contains("build stays green."));
    assert!(seen[1].1.contains("RAW:\n<<<\nand that is all for this week\n>>>"));
}

#[test]
fn blocks_wait_for_enough_finished_sentences_and_a_working_model() {
    let store = Store::memory();
    let settings = Settings::default();
    let target = Target::default();
    let llm = Scripted::new(vec![]);
    let mut circuit = RewriteCircuit::default();
    let to = |rewriter| Destination {
        target: &target,
        category: Category::Other,
        settings: &settings,
        store: &store,
        rewriter,
    };
    let audio = spoken();
    for first in ["too short to bother with.", &FIRST.replace('.', "")] {
        let mut asr = Fixed::detecting(&[first]);
        let mut draft = drafted(&mut asr, &audio);
        assert!(!draft.clean(&to(Some(&llm)), (&mut circuit, 0)), "{first}");
    }
    let mut asr = Fixed::detecting(&[FIRST]);
    let mut draft = drafted(&mut asr, &audio);
    assert!(!draft.clean(&to(None), (&mut circuit, 0)));
    let mut cooling = RewriteCircuit::default();
    cooling.retry_at_ms = 100;
    assert!(!draft.clean(&to(Some(&llm)), (&mut cooling, 0)));
    let mut off = settings.clone();
    off.rewrite.level = Cleanup::None;
    let raw = Destination {
        settings: &off,
        ..to(Some(&llm))
    };
    assert!(!draft.clean(&raw, (&mut circuit, 0)));
    assert!(llm.seen.borrow().is_empty());
}

#[test]
fn a_shared_model_cleans_up_a_block_on_its_own_thread() {
    let store = Store::memory();
    let settings = Settings::default();
    let audio = spoken();
    let mut asr = Fixed::detecting(&[FIRST, "and that is all for this week"]);
    let mut draft = drafted(&mut asr, &audio);
    let llm = speechify_core::llm::Sharing::new(vec![
        Ok("The plan is simple.".into()),
        Ok("That is all for this week.".into()),
    ]);
    let target = Target::default();
    let to = Destination {
        target: &target,
        category: Category::Other,
        settings: &settings,
        store: &store,
        rewriter: Some(&llm),
    };
    let mut circuit = RewriteCircuit::default();
    let thinking = llm.0.lock().unwrap();
    assert!(!draft.clean(&to, (&mut circuit, 0)));
    assert!(draft.cleaning());
    assert!(!draft.clean(&to, (&mut circuit, 0)));
    drop(thinking);
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    while !draft.clean(&to, (&mut circuit, 0)) {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(!draft.cleaning());
    let (paste, record, _) = text(run_live(
        &request(&audio, "A"),
        &mut draft,
        &settings,
        &store,
        &mut asr,
        Some(&llm),
        (&mut circuit, 0),
    ));
    assert_eq!(paste, "The plan is simple. That is all for this week. ");
    assert!(record.rewritten);
    assert_eq!(llm.seen().len(), 2);
}

#[test]
fn finishing_waits_for_a_block_still_with_the_model() {
    let store = Store::memory();
    let settings = Settings::default();
    let audio = spoken();
    let mut asr = Fixed::detecting(&[FIRST, "and that is all for this week"]);
    let mut draft = drafted(&mut asr, &audio);
    let llm = speechify_core::llm::Sharing::new(vec![
        Ok("The plan is simple.".into()),
        Ok("That is all for this week.".into()),
    ]);
    let target = Target::default();
    let to = Destination {
        target: &target,
        category: Category::Other,
        settings: &settings,
        store: &store,
        rewriter: Some(&llm),
    };
    let mut circuit = RewriteCircuit::default();
    assert!(!draft.clean(&to, (&mut circuit, 0)));
    assert!(draft.cleaning());
    let (paste, record, _) = text(run_live(
        &request(&audio, "A"),
        &mut draft,
        &settings,
        &store,
        &mut asr,
        Some(&llm),
        (&mut circuit, 0),
    ));
    assert_eq!(paste, "The plan is simple. That is all for this week. ");
    assert_eq!(
        record.trace.iter().filter(|span| span.stage == Stage::Settle).count(),
        1
    );
}

#[test]
fn a_dictionary_change_while_the_model_thinks_counts_the_right_entry() {
    let store = Store::memory();
    store.add_word("review", "code review", "manual", NOW).unwrap();
    let settings = Settings::default();
    let audio = spoken();
    let mut asr = Fixed::detecting(&[FIRST]);
    let mut draft = drafted(&mut asr, &audio);
    let llm = speechify_core::llm::Sharing::new(vec![Err("down".into())]);
    let target = Target::default();
    let to = Destination {
        target: &target,
        category: Category::Other,
        settings: &settings,
        store: &store,
        rewriter: Some(&llm),
    };
    let mut circuit = RewriteCircuit::default();
    let thinking = llm.0.lock().unwrap();
    assert!(!draft.clean(&to, (&mut circuit, 0)));
    store.add_word("zzz", "aardvark", "manual", NOW).unwrap();
    drop(thinking);
    draft.settle(&to, (&mut circuit, 0));
    let fired: Vec<(bool, i64)> = draft
        .blocks()
        .iter()
        .flat_map(|(_, block)| block.fired.clone())
        .collect();
    store.record_origin_hits(&fired).unwrap();
    let words = store.dictionary().unwrap();
    let hits = |term: &str| words.iter().find(|word| word.term == term).unwrap().hits;
    assert_eq!((hits("code review"), hits("aardvark")), (1, 0));
}

#[test]
fn a_block_the_model_rewrote_is_finished_with_the_settings_current_when_it_lands() {
    const SAID: &str = "um so the new color for the launch page is simple we finish the review on monday we fix whatever it finds on tuesday and wednesday and we ship on thursday morning if nothing else comes up before then and the build stays green.";
    let land = |answer: Result<String>, landing: Settings, category: Category| {
        let store = Store::memory();
        let audio = spoken();
        let mut asr = Fixed::detecting(&[SAID]);
        let mut draft = drafted(&mut asr, &audio);
        let llm = speechify_core::llm::Sharing::new(vec![answer]);
        let target = Target::default();
        let launched = Settings::default();
        let to = |settings, category| Destination {
            target: &target,
            category,
            settings,
            store: &store,
            rewriter: Some(&llm),
        };
        let mut circuit = RewriteCircuit::default();
        let thinking = llm.0.lock().unwrap();
        assert!(!draft.clean(&to(&launched, Category::Other), (&mut circuit, 0)));
        drop(thinking);
        draft.settle(&to(&landing, category), (&mut circuit, 0));
        let steps = draft.steps(Instant::now());
        let mut text_steps: Vec<_> = steps
            .iter()
            .filter(|span| span.stage == "text")
            .map(|span| &span.step)
            .collect();
        let ran = text_steps.len();
        text_steps.sort();
        text_steps.dedup();
        assert_eq!(text_steps.len(), ran);
        draft.blocks()[0].1.clone()
    };
    let spelled = |spelling| Settings {
        spelling,
        ..Settings::default()
    };
    let answer = || Ok("The new color for the launch page is simple.".to_string());
    let kept = land(answer(), spelled(Spelling::Indian), Category::Other);
    let changed = land(answer(), spelled(Spelling::American), Category::Other);
    assert_eq!(kept.text, "The new colour for the launch page is simple.");
    assert_eq!(changed.text, "The new color for the launch page is simple.");
    assert!(changed.rewritten);
    assert_eq!(changed.fixes + 1, kept.fixes);
    let terminal = land(answer(), spelled(Spelling::Indian), Category::Terminal);
    assert_eq!(terminal.text, "The new color for the launch page is simple.");
    assert_eq!(terminal.fixes, changed.fixes);
    let mut raw = spelled(Spelling::Indian);
    raw.rewrite.level = Cleanup::None;
    let unformatted = land(answer(), raw, Category::Other);
    assert_eq!(unformatted.text, kept.text);
    assert_eq!(unformatted.fixes, kept.fixes);
    let failed = land(Err("down".into()), spelled(Spelling::American), Category::Other);
    assert!(!failed.rewritten);
    assert!(failed.text.contains("colour"));
}

#[test]
fn press_enter_and_corrections_keep_their_meaning_across_blocks() {
    let store = Store::memory();
    let settings = Settings {
        press_enter: true,
        ..Settings::default()
    };
    let target = Target::default();
    let audio = spoken();
    let llm = Scripted::new(vec![Ok("All of it, cleaned at the end.".into())]);
    let to = Destination {
        target: &target,
        category: Category::Other,
        settings: &settings,
        store: &store,
        rewriter: Some(&llm),
    };
    let mut circuit = RewriteCircuit::default();
    let ending = format!("{} press enter.", FIRST.trim_end_matches('.'));
    let mut asr = Fixed::detecting(&[&ending]);
    let mut draft = drafted(&mut asr, &audio);
    assert!(!draft.clean(&to, (&mut circuit, 0)));
    let (paste, _, enter) = text(run_live(
        &request(&audio[..5000 * 16], "A"),
        &mut draft,
        &settings,
        &store,
        &mut asr,
        Some(&llm),
        (&mut circuit, 0),
    ));
    assert!(enter && !paste.to_lowercase().contains("press enter"), "{paste}");

    let llm = Scripted::new(vec![
        Ok("The plan is to ship on Thursday.".into()),
        Ok("The plan is to ship on Friday.".into()),
    ]);
    let to = Destination {
        rewriter: Some(&llm),
        ..to
    };
    let mut asr = Fixed::detecting(&[FIRST, "scratch that we ship on friday"]);
    let mut draft = drafted(&mut asr, &audio);
    assert!(draft.clean(&to, (&mut circuit, 0)));
    let (paste, _, _) = text(run_live(
        &request(&audio, "A"),
        &mut draft,
        &settings,
        &store,
        &mut asr,
        Some(&llm),
        (&mut circuit, 0),
    ));
    assert_eq!(paste, "The plan is to ship on Friday. ");
    assert!(llm.seen.borrow()[1].1.contains(FIRST) && !llm.seen.borrow()[1].1.contains("EARLIER"));

    let llm = Scripted::new(vec![
        Ok("First.".into()),
        Ok("The plan for the launch is simple.".into()),
    ]);
    let to = Destination {
        rewriter: Some(&llm),
        ..to
    };
    let correction = format!("no wait {}", FIRST.replace("monday", "tuesday"));
    let longer = [spoken(), vec![0.0; 16_000]].concat();
    let mut asr = Fixed::detecting(&[FIRST, &correction]);
    let mut draft = drafted(&mut asr, &longer);
    assert!(draft.clean(&to, (&mut circuit, 0)));
    let hint = Hint::default();
    let now = &longer[draft.live.consumed_samples()..];
    assert!(draft.live.advance(now, &mut asr, &hint).unwrap());
    assert!(!draft.clean(&to, (&mut circuit, 0)));
    assert!(draft.whole());
    let (paste, _, _) = text(run_live(
        &request(&longer, "A"),
        &mut draft,
        &settings,
        &store,
        &mut asr,
        Some(&llm),
        (&mut circuit, 0),
    ));
    assert_eq!(paste, "The plan for the launch is simple. ");
}

#[test]
fn blocks_a_streaming_model_heard_differently_in_the_end_are_cleaned_up_again() {
    let store = Store::memory();
    let settings = Settings::default();
    let target = Target::default();
    let llm = Scripted::new(vec![
        Ok("The plan for the launch is simple.".into()),
        Ok("The plan for the lunch is simple, and that is all.".into()),
    ]);
    let to = Destination {
        target: &target,
        category: Category::Other,
        settings: &settings,
        store: &store,
        rewriter: Some(&llm),
    };
    let mut circuit = RewriteCircuit::default();
    let audio = tone(3000, 0.3);
    let mut asr = crate::asr::Talker::new(
        &[&format!("{FIRST} And")],
        &format!("{} And that is all.", FIRST.replace("launch", "lunch")),
    );
    let mut live = Live::default();
    assert!(live
        .advance(
            &audio,
            &mut asr,
            &Hint {
                language: "en",
                ..Hint::default()
            }
        )
        .unwrap());
    let mut draft = Draft::new(live);
    assert!(draft.clean(&to, (&mut circuit, 0)));
    let (paste, record, _) = text(run_live(
        &request(&audio, "A"),
        &mut draft,
        &settings,
        &store,
        &mut asr,
        Some(&llm),
        (&mut circuit, 0),
    ));
    assert_eq!(paste, "The plan for the lunch is simple, and that is all. ");
    assert!(record.raw.contains("lunch"));
    let seen = llm.seen.borrow();
    assert!(seen[1].1.contains("lunch") && !seen[1].1.contains("EARLIER"));
}

#[test]
fn blocks_count_the_whole_dictation_for_the_model_and_the_dictionary() {
    let store = Store::memory();
    store.add_word("launch", "Launch", "manual", NOW).unwrap();
    let mut settings = Settings::default();
    settings.rewrite.min_words = 50;
    let audio = spoken();
    let mut asr = Fixed::detecting(&[FIRST]);
    let llm = Scripted::new(vec![]);
    let mut draft = drafted(&mut asr, &audio);
    let early = Destination {
        target: &Target::default(),
        category: Category::Other,
        settings: &settings,
        store: &store,
        rewriter: Some(&llm),
    };
    assert!(!draft.clean(&early, (&mut RewriteCircuit::default(), 0)));
    settings.rewrite.min_words = 40;
    let target = Target::default();
    let llm = Scripted::new(vec![
        Ok("The plan for the launch is simple.".into()),
        Ok("And the launch is on.".into()),
    ]);
    let to = Destination {
        target: &target,
        category: Category::Other,
        settings: &settings,
        store: &store,
        rewriter: Some(&llm),
    };
    let mut circuit = RewriteCircuit::default();
    let audio = spoken();
    let mut asr = Fixed::detecting(&[FIRST, "and the launch is on for this week"]);
    let mut draft = drafted(&mut asr, &audio);
    assert!(draft.clean(&to, (&mut circuit, 0)));
    assert_eq!(llm.seen.borrow().len(), 1);
    assert_eq!(store.dictionary().unwrap()[0].hits, 0);
    let (paste, record, _) = text(run_live(
        &request(&audio, "A"),
        &mut draft,
        &settings,
        &store,
        &mut asr,
        Some(&llm),
        (&mut circuit, 0),
    ));
    assert_eq!(llm.seen.borrow().len(), 2);
    assert!(
        record.rewritten && paste.starts_with("The plan for the Launch is simple. "),
        "{paste}"
    );
    assert_eq!(store.dictionary().unwrap()[0].hits, 2);
}

#[test]
fn blocks_join_lists_on_their_own_lines_and_skip_what_came_to_nothing() {
    assert_eq!(
        join_blocks(
            [
                ("", "We need:\n1. A budget"),
                ("", "2. A colour scheme"),
                ("um", ""),
                ("", "Thanks.")
            ]
            .into_iter(),
            false
        ),
        "We need:\n1. A budget\n2. A colour scheme\nThanks."
    );
    assert_eq!(
        join_blocks([("", "One."), ("", "Two.")].into_iter(), false),
        "One. Two."
    );
    assert_eq!(
        join_blocks(
            [
                ("one", "One."),
                ("New paragraph, two", "Two."),
                ("new line three", "Three."),
                ("new paragraph on the economy", "New paragraph on the economy.")
            ]
            .into_iter(),
            false
        ),
        "One.\n\nTwo.\nThree. New paragraph on the economy."
    );
    assert_eq!(
        join_blocks([("ls", "ls"), ("new line", "new line")].into_iter(), true),
        "ls new line"
    );
    let store = Store::memory();
    let settings = Settings::default();
    let target = Target::default();
    let audio = spoken();
    let filler = format!("{}um.", "um uh ".repeat(20));
    let mut asr = Fixed::detecting(&[&filler, "git status"]);
    let mut draft = drafted(&mut asr, &audio);
    let llm = Scripted::new(vec![Ok("EMPTY".into())]);
    let mut circuit = RewriteCircuit::default();
    let to = Destination {
        target: &target,
        category: Category::Terminal,
        settings: &settings,
        store: &store,
        rewriter: Some(&llm),
    };
    assert!(draft.clean(&to, (&mut circuit, 0)));
    let (paste, record, _) = text(run_live(
        &request(&audio, "Windows Terminal"),
        &mut draft,
        &settings,
        &store,
        &mut asr,
        Some(&llm),
        (&mut circuit, 0),
    ));
    assert_eq!(paste, "git status");
    assert!(!record.rewritten);
    let mut asr = Fixed::detecting(&[&filler, "um"]);
    let mut draft = drafted(&mut asr, &audio);
    let llm = Scripted::new(vec![Ok("EMPTY".into())]);
    let to = Destination {
        rewriter: Some(&llm),
        category: Category::Other,
        ..to
    };
    assert!(draft.clean(&to, (&mut circuit, 0)));
    let outcome = run_live(
        &request(&audio, "A"),
        &mut draft,
        &settings,
        &store,
        &mut asr,
        Some(&llm),
        (&mut circuit, 0),
    );
    assert_eq!(outcome.unwrap(), Outcome::Nothing);
}

#[test]
fn rules_only_dictation_into_a_chat_app() {
    let store = Store::memory();
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    let mut settings = Settings::default();
    settings.rewrite.enabled = false;
    let mut asr = Fixed::new(&["um tell sumit the color is fine"]);
    let audio = tone(2000, 0.3);
    let (paste, record, enter) = text(run(&request(&audio, "WhatsApp"), &settings, &store, &mut asr, None));
    assert_eq!(paste, "Tell Sumedh the colour is fine ");
    assert_eq!(record.text, "Tell Sumedh the colour is fine");
    assert_eq!(
        (record.category, record.words, record.rewritten, record.fixes),
        (Category::Personal, 6, false, 3)
    );
    assert_eq!(
        (record.duration_ms, record.speech_ms, record.created_at),
        (2000, 2000, NOW.now)
    );
    assert_eq!(record.speech_model, "fixed");
    assert!(!enter);
    assert_eq!(asr.heard[0].1, "en");
    assert_eq!(asr.heard[0].2, vec!["Sumedh"]);
    assert_eq!(store.dictionary().unwrap()[0].hits, 1);
}

#[test]
fn silence_noise_and_phantoms_produce_nothing() {
    let store = Store::memory();
    let settings = Settings::default();
    let mut asr = Fixed::new(&["[BLANK_AUDIO]", "Thank you.", "um uh"]);
    assert_eq!(
        run(&request(&[0.0; 16_000], "A"), &settings, &store, &mut asr, None).unwrap(),
        Outcome::Silent
    );
    assert!(asr.heard.is_empty());
    let short = tone(300, 0.3);
    assert_eq!(
        run(&request(&short, "A"), &settings, &store, &mut asr, None).unwrap(),
        Outcome::Nothing
    );
    assert_eq!(
        run(&request(&short, "A"), &settings, &store, &mut asr, None).unwrap(),
        Outcome::Nothing
    );
    assert_eq!(
        run(&request(&tone(2000, 0.3), "A"), &settings, &store, &mut asr, None).unwrap(),
        Outcome::Nothing
    );
    let mut failing = Fixed {
        answers: vec![Err("engine down".into())],
        ..Fixed::new(&[])
    };
    assert_eq!(
        run(&request(&short, "A"), &settings, &store, &mut failing, None).unwrap_err(),
        "engine down"
    );
}

#[test]
fn the_language_model_rewrites_and_rules_finish() {
    let store = Store::memory();
    store
        .add_example(Category::Work, "uh ping me", "Ping me.", NOW)
        .unwrap();
    let settings = Settings::default();
    let mut asr = Fixed::new(&["so um the organization needs two things one a budget two a color scheme"]);
    let llm = Scripted::new(vec![Ok(
        "The organization needs two things:\n1. A budget\n2. A color scheme".into(),
    )]);
    let audio = tone(3000, 0.3);
    let (paste, record, _) = text(run(&request(&audio, "Slack"), &settings, &store, &mut asr, Some(&llm)));
    assert_eq!(
        paste,
        "The organisation needs two things:\n1. A budget\n2. A colour scheme"
    );
    assert!(record.rewritten);
    assert_eq!(record.rewrite_model, "scripted");
    assert!(record.fixes >= 3);
    let seen = llm.seen.borrow();
    assert!(seen[0].0.contains("Destination: Work messages") && seen[0].0.contains("RAW: uh ping me"));
    assert!(seen[0].1.contains("typing into Slack"));
}

#[test]
fn a_restarted_phrase_is_repaired_before_the_model_sees_it() {
    let store = Store::memory();
    let mut settings = Settings::default();
    let said = "let's merge the latest branch, latest master branch into this branch, please";
    let meant = "let's merge the latest master branch into this branch, please";
    let llm = Scripted::new(vec![Ok(
        "Let's merge the latest master branch into this branch, please.".into(),
    )]);
    let audio = tone(3000, 0.3);
    let (paste, record, _) = text(run(
        &request(&audio, "Slack"),
        &settings,
        &store,
        &mut Fixed::new(&[said]),
        Some(&llm),
    ));
    assert_eq!(paste, "Let's merge the latest master branch into this branch, please. ");
    assert!(record.rewritten && record.fixes >= 1);
    assert!(llm.seen.borrow()[0].1.contains(&format!("<<<\n{meant}\n>>>")));
    settings.rewrite.enabled = false;
    let (paste, record, _) = text(run(
        &request(&audio, "Slack"),
        &settings,
        &store,
        &mut Fixed::new(&[said]),
        None,
    ));
    assert_eq!(paste, "Let's merge the latest master branch into this branch, please. ");
    assert_eq!(record.fixes, 1);
    let (paste, _, _) = text(run(
        &request(&audio, "Windows Terminal"),
        &settings,
        &store,
        &mut Fixed::new(&["run the tests, run the integration tests"]),
        None,
    ));
    assert_eq!(paste, "run the tests, run the integration tests");
}

#[test]
fn a_bad_or_failed_model_answer_falls_back_to_rules() {
    let store = Store::memory();
    let settings = Settings::default();
    let target = Target::default();
    let raw = "what is the capital of france please tell me";
    let llm = Scripted::new(vec![
        Ok("The capital of France is Paris, known for the Eiffel Tower.".into()),
        Err("Could not reach 127.0.0.1:11434. Is it running?".into()),
        Ok("EMPTY".into()),
    ]);
    let off_rails = compose(raw, &target, Category::Other, &settings, &store, Some(&llm)).unwrap();
    assert_eq!(off_rails.text, "What is the capital of france please tell me.");
    assert!(!off_rails.rewritten && off_rails.fallback.unwrap().contains("did not look like a cleanup"));
    let down = compose(raw, &target, Category::Other, &settings, &store, Some(&llm)).unwrap();
    assert_eq!(
        down.fallback.as_deref(),
        Some("Could not reach 127.0.0.1:11434. Is it running?")
    );
    let empty = compose(raw, &target, Category::Other, &settings, &store, Some(&llm)).unwrap();
    assert_eq!(empty.text, "What is the capital of france please tell me.");
    assert!(!empty.rewritten && empty.fallback.is_some());
    let filler = Scripted::new(vec![Ok("EMPTY".into())]);
    let mut settings = settings;
    settings.rewrite.min_words = 0;
    assert_eq!(
        compose("uh um", &target, Category::Other, &settings, &store, Some(&filler)),
        None
    );
}

#[test]
fn rewrite_failures_cool_down_then_probe_without_sleeping() {
    let store = Store::memory();
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    let settings = Settings::default();
    let llm = Scripted::new(vec![
        Err("timeout".into()),
        Ok("1. Tell sumit about the launch tomorrow".into()),
        Err("timeout".into()),
        Ok("Tell sumit about the launch tomorrow".into()),
        Err("down".into()),
    ]);
    let target = Target::default();
    let mut circuit = RewriteCircuit::default();
    let mut run = |now| {
        compose_guarded(
            "tell sumit about the launch tomorrow",
            &target,
            Category::Work,
            &settings,
            &store,
            Some(&llm),
            (&mut circuit, now),
        )
        .unwrap()
    };
    assert!(run(0).fallback.unwrap().contains("timeout"));
    assert!(run(100).fallback.unwrap().contains("did not look"));
    let skipped = run(60_099);
    assert_eq!(skipped.text, "Tell Sumedh about the launch tomorrow.");
    assert_eq!(skipped.rewrite_ms, 0);
    assert!(skipped.fallback.unwrap().contains("temporarily skipped"));
    assert!(run(60_100).fallback.unwrap().contains("timeout"));
    assert!(run(120_100).rewritten);
    assert!(run(120_101).fallback.unwrap().contains("down"));
    assert!(!circuit.cooling(120_102));
    assert_eq!(circuit.failures(), 1);
    assert_eq!(llm.seen.borrow().len(), 5);
    assert_eq!(store.dictionary().unwrap()[0].hits, 6);
}

#[test]
fn a_cooling_breaker_still_returns_nothing_for_fillers() {
    let store = Store::memory();
    let mut settings = Settings::default();
    settings.rewrite.min_words = 0;
    let llm = Scripted::new(vec![]);
    let mut circuit = RewriteCircuit::default();
    circuit.retry_at_ms = 100;
    assert_eq!(
        compose_guarded(
            "um uh",
            &Target::default(),
            Category::Work,
            &settings,
            &store,
            Some(&llm),
            (&mut circuit, 0)
        ),
        None
    );
}

#[test]
fn short_dictations_and_disabled_models_skip_the_rewrite() {
    let store = Store::memory();
    let mut settings = Settings::default();
    let llm = Scripted::new(vec![]);
    let target = Target::default();
    let short = compose(
        "sounds good to me",
        &target,
        Category::Personal,
        &settings,
        &store,
        Some(&llm),
    )
    .unwrap();
    assert_eq!(
        (short.text.as_str(), short.rewritten, short.fallback),
        ("Sounds good to me", false, None)
    );
    settings.rewrite.enabled = false;
    compose(
        "this one is long enough to be rewritten normally",
        &target,
        Category::Other,
        &settings,
        &store,
        Some(&llm),
    )
    .unwrap();
    assert!(llm.seen.borrow().is_empty());
    assert_eq!(compose("  ", &target, Category::Other, &settings, &store, None), None);
    assert_eq!(compose("um", &target, Category::Other, &settings, &store, None), None);
}

#[test]
fn raw_mode_applies_only_the_users_own_words() {
    let store = Store::memory();
    store.save_snippet(None, "my email", "me@example.com").unwrap();
    let mut settings = Settings::default();
    settings.rewrite.level = Cleanup::None;
    let composed = compose(
        "um send it to my email",
        &Target::default(),
        Category::Other,
        &settings,
        &store,
        None,
    )
    .unwrap();
    assert_eq!(composed.text, "um send it to me@example.com");
    assert_eq!(composed.fixes, 1);
    assert_eq!(store.snippets().unwrap()[0].hits, 1);
}

#[test]
fn press_enter_is_opt_in_and_only_at_the_end() {
    let store = Store::memory();
    let mut settings = Settings::default();
    settings.rewrite.enabled = false;
    settings.styles.other = Style::Formal;
    let target = Target::default();
    let off = compose(
        "search for flights, press enter.",
        &target,
        Category::Other,
        &settings,
        &store,
        None,
    )
    .unwrap();
    assert_eq!(
        (off.text.as_str(), off.press_enter),
        ("Search for flights, press enter.", false)
    );
    settings.press_enter = true;
    let on = compose(
        "search for flights, press enter.",
        &target,
        Category::Other,
        &settings,
        &store,
        None,
    )
    .unwrap();
    assert_eq!((on.text.as_str(), on.press_enter), ("Search for flights.", true));
    let alone = compose("Press Enter", &target, Category::Other, &settings, &store, None).unwrap();
    assert_eq!((alone.text.as_str(), alone.press_enter), ("", true));
    let middle = compose(
        "press enter to continue",
        &target,
        Category::Other,
        &settings,
        &store,
        None,
    )
    .unwrap();
    assert!(!middle.press_enter);
    let mut asr = Fixed::new(&["press enter"]);
    let audio = tone(1500, 0.3);
    let (paste, _, enter) = text(run(&request(&audio, "A"), &settings, &store, &mut asr, None));
    assert_eq!((paste.as_str(), enter), ("", true));
}

#[test]
fn terminals_get_no_trailing_space_or_restyling() {
    let store = Store::memory();
    let mut settings = Settings::default();
    settings.rewrite.enabled = false;
    let mut asr = Fixed::new(&["git status"]);
    let audio = tone(1000, 0.3);
    let (paste, record, _) = text(run(
        &request(&audio, "Windows Terminal"),
        &settings,
        &store,
        &mut asr,
        None,
    ));
    assert_eq!(paste, "git status");
    assert_eq!(record.category, Category::Terminal);
}

#[test]
fn command_mode_rewrites_the_selection() {
    let store = Store::memory();
    let settings = Settings::default();
    let audio = tone(1500, 0.3);
    let mut req = request(&audio, "Notes");
    req.command = true;
    req.selection = "helo wrld";
    let mut asr = Fixed::new(&["fix the typos", "fix the typos", "fix the typos"]);
    let llm = Scripted::new(vec![Ok("\"Hello world\"".into()), Ok(" ".into())]);
    let (paste, record, _) = text(run(&req, &settings, &store, &mut asr, Some(&llm)));
    assert_eq!(paste, "Hello world");
    assert!(record.command && record.rewritten);
    assert_eq!(record.raw, "fix the typos");
    let stages: Vec<Stage> = record.trace.iter().map(|span| span.stage).collect();
    for stage in [Stage::Speech, Stage::Model, Stage::Cleanup, Stage::Piece] {
        assert!(stages.contains(&stage), "{stage:?} in {stages:?}");
    }
    let model = record.trace.iter().find(|span| span.stage == Stage::Model).unwrap();
    assert_eq!(
        (model.detail.words, model.detail.model),
        (Some(3), Some(ModelTime::default()))
    );
    assert!(llm.seen.borrow()[0].1.contains("helo wrld"));
    assert_eq!(
        run(&req, &settings, &store, &mut asr, Some(&llm)).unwrap_err(),
        "The language model returned nothing for that command"
    );
    assert!(run(&req, &settings, &store, &mut asr, None)
        .unwrap_err()
        .starts_with("Command Mode needs the language model"));
}
