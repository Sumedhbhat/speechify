use super::{drafted, request, spoken, text, FIRST, NOW};
use speechify_core::asr::{Fixed, Hint};
use speechify_core::audio::tone;
use speechify_core::context::{Category, Target};
use speechify_core::llm::{Rewriter, Scripted, Sharing};
use speechify_core::pipeline::recognize::Live;
use speechify_core::pipeline::*;
use speechify_core::services::RewriteCircuit;
use speechify_core::settings::{Cleanup, Settings, Spelling};
use speechify_core::store::Store;
use speechify_core::trace::Stage;
use speechify_core::Result;
use std::time::Instant;

#[test]
fn a_long_dictation_is_cleaned_up_in_blocks_while_it_is_spoken() {
    let store = Store::memory();
    let settings = Settings {
        press_enter: true,
        ..Settings::default()
    };
    let audio = spoken();
    let mut asr = Fixed::detecting(&[FIRST, "and that is all for this week press enter"]);
    let mut draft = Draft::default();
    let llm = Scripted::new(vec![
            Ok("The plan for the launch is simple. We finish the review on Monday, fix what it finds on Tuesday and Wednesday, and ship on Thursday morning if the build stays green.".into()),
            Ok("And that is all for this week.".into()),
        ]);
    let request = request(&audio, "WhatsApp");
    let mut circuit = RewriteCircuit::default();
    let mut pipeline = DictationPipeline::new(&settings, &store, &mut asr, Some(&llm));
    pipeline.listen(
        &mut draft,
        &audio[..5000 * 16],
        &request.target,
        false,
        (&mut circuit, 0),
    );
    assert_eq!(llm.seen.borrow().len(), 1);
    assert!(!llm.seen.borrow()[0].1.contains("EARLIER"));
    pipeline.listen(&mut draft, &[], &request.target, false, (&mut circuit, 0));
    assert_eq!(llm.seen.borrow().len(), 1);
    let outcome = pipeline.finish(&request, &mut draft, (&mut circuit, 0));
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
    assert_eq!(
        record.steps.iter().filter(|step| step.step == "joined_style").count(),
        1
    );
    assert_eq!(record.steps.last().unwrap().step, "joined_style");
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
    let llm = Sharing::new(vec![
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
    let (paste, record, _) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&audio, "A"),
        &mut draft,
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
    let llm = Sharing::new(vec![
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
    let (paste, record, _) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&audio, "A"),
        &mut draft,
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
    let llm = Sharing::new(vec![Err("down".into())]);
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
    let (paste, _, _) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&audio[..5000 * 16], "A"),
        &mut draft,
        (&mut circuit, 0),
    ));
    assert!(paste.contains("code review"), "{paste}");
    let words = store.dictionary().unwrap();
    let hits = |term: &str| words.iter().find(|word| word.term == term).unwrap().hits;
    assert_eq!((hits("code review"), hits("aardvark")), (1, 0));
}

#[test]
fn a_block_the_model_rewrote_is_finished_with_the_settings_current_when_it_lands() {
    const SAID: &str = "um so the new color for the launch page is simple we finish the review on monday we fix whatever it finds on tuesday and wednesday and we ship on thursday morning if nothing else comes up before then and the build stays green.";
    let land = |answer: Result<String>, landing: Settings, app: &str| {
        let store = Store::memory();
        let audio = spoken();
        let mut asr = Fixed::detecting(&[SAID]);
        let mut draft = drafted(&mut asr, &audio);
        let llm = Sharing::new(vec![answer]);
        let target = Target::default();
        let launched = Settings::default();
        let to = Destination {
            target: &target,
            category: Category::Other,
            settings: &launched,
            store: &store,
            rewriter: Some(&llm),
        };
        let mut circuit = RewriteCircuit::default();
        let thinking = llm.0.lock().unwrap();
        assert!(!draft.clean(&to, (&mut circuit, 0)));
        drop(thinking);
        let (paste, record, _) = text(DictationPipeline::new(&landing, &store, &mut asr, Some(&llm)).finish(
            &request(&audio[..5000 * 16], app),
            &mut draft,
            (&mut circuit, 0),
        ));
        let mut text_steps: Vec<_> = record
            .steps
            .iter()
            .filter(|span| span.stage == "text")
            .map(|span| &span.step)
            .collect();
        let ran = text_steps.len();
        text_steps.sort();
        text_steps.dedup();
        assert_eq!(text_steps.len(), ran);
        assert_eq!(paste.trim_end(), record.text);
        record
    };
    let spelled = |spelling| Settings {
        spelling,
        ..Settings::default()
    };
    let answer = || Ok("The new color for the launch page is simple.".to_string());
    let kept = land(answer(), spelled(Spelling::Indian), "A");
    let changed = land(answer(), spelled(Spelling::American), "A");
    assert_eq!(kept.text, "The new colour for the launch page is simple.");
    assert_eq!(changed.text, "The new color for the launch page is simple.");
    assert!(changed.rewritten);
    assert_eq!(changed.fixes + 1, kept.fixes);
    let terminal = land(answer(), spelled(Spelling::Indian), "Windows Terminal");
    assert_eq!(terminal.category, Category::Terminal);
    assert_eq!(terminal.text, "The new color for the launch page is simple.");
    assert_eq!(terminal.fixes, changed.fixes);
    let mut raw = spelled(Spelling::Indian);
    raw.rewrite.level = Cleanup::None;
    let unformatted = land(answer(), raw, "A");
    assert_eq!(unformatted.text, kept.text);
    assert_eq!(unformatted.fixes, kept.fixes);
    let failed = land(Err("down".into()), spelled(Spelling::American), "A");
    assert!(!failed.rewritten);
    assert!(failed.text.contains("colour"));
}

struct Lost;

struct Panics;

impl Rewriter for Panics {
    fn rewrite(&self, _: &str, _: &str) -> Result<String> {
        panic!("the model process went away")
    }
    fn model(&self) -> &str {
        "lost"
    }
}

impl Rewriter for Lost {
    fn rewrite(&self, _: &str, _: &str) -> Result<String> {
        Err("still down".into())
    }
    fn model(&self) -> &str {
        "lost"
    }
    fn share(&self) -> Option<Box<dyn Rewriter + Send>> {
        Some(Box::new(Panics))
    }
}

#[test]
fn a_block_whose_cleanup_was_lost_is_finished_by_the_rules_and_counts_as_a_failure() {
    let store = Store::memory();
    store.add_word("review", "code review", "manual", NOW).unwrap();
    let settings = Settings::default();
    let audio = spoken();
    let mut asr = Fixed::detecting(&[FIRST, "and that is all for this week"]);
    let mut draft = drafted(&mut asr, &audio);
    let target = Target::default();
    let to = Destination {
        target: &target,
        category: Category::Other,
        settings: &settings,
        store: &store,
        rewriter: Some(&Lost),
    };
    let mut circuit = RewriteCircuit::default();
    assert!(!draft.clean(&to, (&mut circuit, 0)));
    assert!(draft.cleaning());
    assert_eq!(Panics.model(), "lost");
    let (paste, record, _) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&Lost)).finish(
        &request(&audio, "A"),
        &mut draft,
        (&mut circuit, 0),
    ));
    assert!(paste.starts_with("So the plan for the launch is simple"), "{paste}");
    assert!(
        paste.contains("code review") && paste.ends_with("And that is all for this week. "),
        "{paste}"
    );
    assert!(!record.rewritten);
    assert_eq!(circuit.failures(), 2);
    assert!(circuit.cooling(0));
    let models = record.trace.iter().filter(|span| span.stage == Stage::Model).count();
    assert_eq!(models, 2);
    assert_eq!(store.dictionary().unwrap()[0].hits, 1);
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
    let (paste, _, enter) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&audio[..5000 * 16], "A"),
        &mut draft,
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
    let (paste, _, _) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&audio, "A"),
        &mut draft,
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
    let (paste, _, _) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&longer, "A"),
        &mut draft,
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
    let (paste, record, _) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&audio, "A"),
        &mut draft,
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
    let (paste, record, _) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&audio, "A"),
        &mut draft,
        (&mut circuit, 0),
    ));
    assert_eq!(llm.seen.borrow().len(), 2);
    assert!(
        record.rewritten && paste.starts_with("The plan for the Launch is simple. "),
        "{paste}"
    );
    assert_eq!(store.dictionary().unwrap()[0].hits, 2);
}

fn joined(app: &str, category: Category, (block, answer): (&str, &str), (rest, last): (&str, &str)) -> String {
    let store = Store::memory();
    let settings = Settings::default();
    let target = Target::default();
    let audio = spoken();
    let mut asr = Fixed::detecting(&[block, rest]);
    let mut draft = drafted(&mut asr, &audio);
    let llm = Scripted::new(vec![Ok(answer.into()), Ok(last.into())]);
    let mut circuit = RewriteCircuit::default();
    let to = Destination {
        target: &target,
        category,
        settings: &settings,
        store: &store,
        rewriter: Some(&llm),
    };
    assert!(draft.clean(&to, (&mut circuit, 0)));
    let (paste, _, _) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&audio, app),
        &mut draft,
        (&mut circuit, 0),
    ));
    paste
}

#[test]
fn blocks_join_as_sentences_lists_and_spoken_breaks() {
    const PLAN: &str = "The plan is simple. We ship on Thursday.";
    let prose = |rest, last| joined("A", Category::Other, (FIRST, PLAN), (rest, last));
    assert_eq!(
        prose("and that is all", "And that is all."),
        "The plan is simple. We ship on Thursday. And that is all. "
    );
    assert_eq!(
        prose(
            "first, check the invoice. second, pay the supplier.",
            "1. Check the invoice\n2. Pay the supplier"
        ),
        "The plan is simple. We ship on Thursday.\n1. Check the invoice\n2. Pay the supplier"
    );
    assert_eq!(
        prose("new paragraph that is all for this week", "That is all for this week."),
        "The plan is simple. We ship on Thursday.\n\nThat is all for this week."
    );
    assert_eq!(
        prose("New paragraph, the results were good", "The results were good."),
        "The plan is simple. We ship on Thursday.\n\nThe results were good."
    );
    assert_eq!(
        prose("um new line eggs and milk", "Eggs and milk."),
        "The plan is simple. We ship on Thursday.\nEggs and milk."
    );
    assert_eq!(
        prose(" next line. eggs and milk", "Eggs and milk."),
        "The plan is simple. We ship on Thursday.\nEggs and milk."
    );
    assert_eq!(
        prose("eggs and milk, new line", "Eggs and milk."),
        "The plan is simple. We ship on Thursday. Eggs and milk. "
    );
    assert_eq!(
        prose(
            "new paragraph on the economy we did well",
            "New paragraph on the economy: we did well."
        ),
        "The plan is simple. We ship on Thursday. New paragraph on the economy: we did well. "
    );
    let typed = joined(
        "Windows Terminal",
        Category::Terminal,
        (FIRST, FIRST),
        ("new line git status", "new line git status"),
    );
    assert_eq!(typed, format!("{FIRST} new line git status"));
}

#[test]
fn blocks_skip_what_came_to_nothing() {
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
    let (paste, record, _) = text(DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&audio, "Windows Terminal"),
        &mut draft,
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
    let outcome = DictationPipeline::new(&settings, &store, &mut asr, Some(&llm)).finish(
        &request(&audio, "A"),
        &mut draft,
        (&mut circuit, 0),
    );
    assert_eq!(outcome.unwrap(), Outcome::Nothing);
}

#[test]
fn command_mode_listens_without_cleaning_the_instruction_in_blocks() {
    let store = Store::memory();
    let settings = Settings::default();
    let mut asr = Fixed::detecting(&[FIRST]);
    let llm = Scripted::new(vec![]);
    let mut draft = Draft::default();
    let mut pipeline = DictationPipeline::new(&settings, &store, &mut asr, Some(&llm));
    pipeline.listen(
        &mut draft,
        &spoken()[..5000 * 16],
        &Target::default(),
        true,
        (&mut RewriteCircuit::default(), 0),
    );
    assert_eq!(draft.live.pieces(), [FIRST]);
    assert!(llm.seen.borrow().is_empty());
}
