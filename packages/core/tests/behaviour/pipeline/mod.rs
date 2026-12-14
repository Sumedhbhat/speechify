mod audio;
mod live;
mod recognize;
mod teacher;
mod text;

use speechify_core::asr::Fixed;
use speechify_core::asr::Hint;
use speechify_core::audio::tone;
use speechify_core::context::{Category, Target};
use speechify_core::llm::Scripted;
use speechify_core::pipeline::recognize::Live;
use speechify_core::pipeline::*;
use speechify_core::services::RewriteCircuit;
use speechify_core::settings::{Cleanup, Settings, Style};
use speechify_core::store::{Clock, Dictation, Store};
use speechify_core::trace::{ModelTime, Stage};
use speechify_core::Result;

pub const NOW: Clock = Clock {
    now: 1_800_000_000,
    offset_min: 330,
};

pub fn request<'a>(audio: &'a [f32], app: &str) -> Request<'a> {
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
    pub fn text(outcome: Result<Outcome>) -> (String, Dictation, bool) {
        let outcome = outcome.unwrap();
        let shown = format!("{outcome:?}");
        let Outcome::Text { paste, record, press_enter } = outcome else { panic!("not text: {shown}") };
        (paste, *record, press_enter)
    }

pub const FIRST: &str = "um so the plan for the launch is simple we finish the review on monday we fix whatever it finds on tuesday and wednesday and we ship on thursday morning if nothing else comes up before then and the build stays green.";

pub fn drafted(asr: &mut Fixed, audio: &[f32]) -> Draft {
    let mut live = Live::default();
    let hint = Hint {
        language: "en",
        vocabulary: &[],
        previous: "",
    };
    assert!(live.advance(&audio[..5000 * 16], asr, &hint).unwrap());
    Draft::new(live)
}

pub fn spoken() -> Vec<f32> {
    [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat()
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
    req.target.process = "notes.exe".into();
    req.target.title = "Meeting notes".into();
    let (paste, record, enter) = text(run(&req, &settings, &store, &mut asr, Some(&llm)));
    assert_eq!(paste, "Hello world");
    assert_eq!(record.text, paste);
    assert_eq!(record.app, req.target.app);
    assert_eq!(record.process, req.target.process);
    assert_eq!(record.title, req.target.title);
    assert_eq!(record.offset_min, req.clock.offset_min);
    assert_eq!((record.fixes, enter), (0, false));
    assert!(record.command && record.rewritten);
    assert_eq!((record.words, record.rewrite_model.as_str()), (2, "scripted"));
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

#[test]
fn a_dictation_is_kept_in_history_with_a_record_of_every_step() {
    let store = Store::memory();
    let mut settings = Settings::default();
    settings.rewrite.enabled = false;
    let audio = [vec![0.0; 16_000], tone(2000, 0.3), vec![0.0; 16_000]].concat();
    let mut asr = Fixed::detecting(&["um tell them the color is fine"]);
    let mut req = request(&audio, "Slack");
    req.clock = Clock {
        now: 4_500_000_000,
        offset_min: -210,
    };
    req.target.process = "slack.exe".into();
    req.target.title = "Private \"notes\" — 📝".into();
    let (paste, record, _) = text(run(&req, &settings, &store, &mut asr, None));
    assert_eq!(paste, "Tell them the colour is fine. ");
    let ran: Vec<(&str, &str)> = record
        .steps
        .iter()
        .map(|step| (step.stage.as_str(), step.step.as_str()))
        .collect();
    let text_steps: Vec<&str> = speechify_core::pipeline::text::dictation_steps()
        .iter()
        .filter(|step| step.name != "joined_style")
        .map(|step| step.name)
        .collect();
    assert_eq!(ran[0], ("audio", "speech"));
    assert_eq!(ran[1..].iter().map(|(_, step)| *step).collect::<Vec<_>>(), text_steps);
    assert!(record.steps[0].changed && record.steps[0].before == "64000 samples");
    let changed: Vec<&str> = record.steps[1..]
        .iter()
        .filter(|step| step.changed)
        .map(|step| step.step.as_str())
        .collect();
    assert_eq!(changed, ["fillers", "spelling", "style"]);
    let id = store.add_dictation(&record).unwrap();
    assert_eq!(store.steps(id).unwrap(), record.steps);
    let saved = store.history("", 10, 0).unwrap().remove(0);
    assert!(saved.steps.is_empty());
    assert_eq!(
        (saved.created_at, saved.offset_min),
        (req.clock.now, req.clock.offset_min)
    );
    assert_eq!(saved.app, req.target.app);
    assert_eq!(saved.process, req.target.process);
    assert_eq!(saved.title, req.target.title);
    assert_eq!((saved.category, saved.words, saved.fixes), (Category::Work, 6, 2));
    assert!(saved.speech_ms > 0 && !saved.rewritten && saved.rewrite_model.is_empty());
    assert!(!serde_json::to_string(&saved.trace).unwrap().contains("Private"));
}
