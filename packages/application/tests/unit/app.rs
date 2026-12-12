use super::*;
use crate::hotkey::Bind;
use speechify_core::asr::{Fixed, Shared};
use speechify_core::audio::tone;
use speechify_core::llm::{Scripted, Sharing};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Fake {
    log: Vec<String>,
    bars: Vec<Bar>,
    audio: Vec<f32>,
    focus: Option<Focus>,
    now: u64,
    mic_error: Option<String>,
    paste_error: Option<String>,
    copy_error: Option<String>,
    saved: Vec<String>,
    save_fails: bool,
    selected: Option<String>,
    selection_reads: u32,
    switched_to: Option<(&'static str, &'static str)>,
}

impl Platform for Fake {
    fn start_capture(&mut self, microphone: &str) -> Result<()> {
        self.log.push(format!("start:{microphone}"));
        self.mic_error.clone().map_or(Ok(()), Err)
    }
    fn stop_capture(&mut self) -> Vec<f32> {
        self.log.push("stop".into());
        self.audio.clone()
    }
    fn recorded(&mut self, from: usize) -> Vec<f32> {
        self.audio.get(from..).unwrap_or_default().to_vec()
    }
    fn target(&mut self) -> Target {
        let (app, process) = self.switched_to.unwrap_or(("Slack", "slack.exe"));
        Target {
            app: app.into(),
            process: process.into(),
            title: "general".into(),
        }
    }
    fn focus(&mut self) -> Focus {
        self.focus.unwrap_or(Focus::Editable)
    }
    fn selection(&mut self) -> String {
        self.selection_reads += 1;
        self.selected.clone().unwrap_or_else(|| "selected words".into())
    }
    fn paste(&mut self, text: &str, keys: PasteKeys, restore_ms: u64) -> Result<()> {
        // The clipboard-restore delay differs by operating system; the tests
        // only care that the controller asked for the right one.
        let usual = restore_ms == restore_delay_ms(&self.target(), Os::current());
        let delay = ["unusual delay", "usual delay"][usize::from(usual)];
        self.log.push(format!("paste:{text}|{keys:?}|{delay}"));
        self.paste_error.clone().map_or(Ok(()), Err)
    }
    fn copy(&mut self, text: &str) -> Result<()> {
        self.log.push(format!("copy:{text}"));
        self.copy_error.clone().map_or(Ok(()), Err)
    }
    fn press_enter(&mut self) {
        self.log.push("enter".into());
    }
    fn chime(&mut self, chime: Chime) {
        self.log.push(format!("chime:{chime:?}"));
    }
    fn mute(&mut self, on: bool) {
        self.log.push(format!("mute:{on}"));
    }
    fn show(&mut self, bar: Bar) {
        self.bars.push(bar);
    }
    fn save_audio(&mut self, name: &str, samples: &[f32]) -> Result<()> {
        if self.save_fails {
            return Err("disk full".into());
        }
        self.saved.push(format!("{name}:{}", samples.len()));
        Ok(())
    }
    fn load_audio(&self, name: &str) -> Result<Vec<f32>> {
        Ok(tone(1000 + name.len(), 0.3))
    }
    fn delete_audio(&mut self, name: &str) {
        self.log.push(format!("delete:{name}"));
    }
    fn clock(&self) -> Clock {
        Clock {
            now: 1_800_000_000 + self.now as i64 / 1000,
            offset_min: 330,
        }
    }
    fn monotonic_ms(&self) -> u64 {
        self.now
    }
}

struct Models {
    asr: Fixed,
    llm: Option<Scripted>,
    shared: Option<Shared<Fixed>>,
    sharing: Option<Sharing>,
    teacher_asr: Fixed,
    broken: Option<String>,
    warmed: u32,
    loads: u32,
    loaded: bool,
    busy: bool,
}

impl Engines for Models {
    fn everyday(&mut self, _: &Settings) -> Result<(&mut dyn Recognizer, Option<&dyn Rewriter>)> {
        if let Some(error) = &self.broken {
            return Err(error.clone());
        }
        let llm = match &self.sharing {
            Some(sharing) => Some(sharing as &dyn Rewriter),
            None => self.llm.as_ref().map(|llm| llm as &dyn Rewriter),
        };
        match &mut self.shared {
            Some(shared) => Ok((shared, llm)),
            None => Ok((&mut self.asr, llm)),
        }
    }
    fn teacher(&mut self, _: &Settings) -> Result<(&mut dyn Recognizer, Option<&dyn Rewriter>)> {
        if let Some(error) = &self.broken {
            return Err(error.clone());
        }
        Ok((&mut self.teacher_asr, None))
    }
    fn warm(&mut self, _: &Settings) {
        self.warmed += 1;
    }
    fn preload(&mut self, _: &Settings) {
        self.loads += 1;
        self.loaded = true;
    }
    fn standby(&mut self, _: &Settings) {}
    fn release(&mut self) -> bool {
        self.loaded &= self.busy;
        !self.busy
    }
}

fn app(heard: &[&str]) -> Controller<Fake, Models> {
    let store = Store::memory();
    let mut settings = Settings::default();
    settings.rewrite.enabled = false;
    store.save_settings(&settings).unwrap();
    let platform = Fake {
        audio: tone(2000, 0.3),
        ..Fake::default()
    };
    Controller::new(
        platform,
        Models {
            asr: Fixed::new(heard),
            llm: None,
            shared: None,
            sharing: None,
            teacher_asr: Fixed::new(&[]),
            broken: None,
            warmed: 0,
            loads: 0,
            loaded: false,
            busy: false,
        },
        store,
    )
}

#[test]
fn the_library_plans_the_first_run_then_builds_the_controller() {
    let library = crate::library::tests::library("first-run");
    let models = || Models {
        asr: Fixed::new(&[]),
        llm: None,
        shared: None,
        sharing: None,
        teacher_asr: Fixed::new(&[]),
        broken: None,
        warmed: 0,
        loads: 0,
        loaded: false,
        busy: false,
    };
    let probes = std::cell::Cell::new(0);
    let probe = || {
        probes.set(probes.get() + 1);
        Vec::new()
    };
    let first = library.controller(Fake::default(), models(), probe).unwrap();
    assert!(!first.settings().rewrite.enabled, "no graphics card: rules only");
    assert_eq!(first.settings().rewrite.url, "http://127.0.0.1:11434");
    assert_eq!(first.settings().rewrite.model, "qwen3:1.7b");
    assert!(first.store.get("first_run_plan").is_some());

    let mut settings = library.settings();
    settings.sounds = false;
    settings.rewrite.url = "http://127.0.0.1:18080/v1".into();
    library.save_settings(&settings, |_| Ok(())).unwrap();
    let again = library.controller(Fake::default(), models(), probe).unwrap();
    assert!(!again.settings().sounds);
    assert_eq!(again.settings().rewrite.url, settings.rewrite.url);
    assert_eq!(probes.get(), 1, "only the first start probes devices");

    let library = crate::library::tests::with_missing_data_dir(library);
    assert!(library.controller(Fake::default(), models(), probe).is_err());
}

fn dictate(app: &mut Controller<Fake, Models>) {
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 2000;
    app.handle(Event::Up(Bind::PushToTalk));
}

fn set(app: &mut Controller<Fake, Models>, change: impl Fn(&mut Settings)) {
    let mut settings = app.store.settings();
    change(&mut settings);
    app.store.save_settings(&settings).unwrap();
}

#[test]
fn the_speech_model_unloads_once_unused_for_the_chosen_time() {
    const QUARTER_HOUR: u64 = 15 * 60_000;
    let mut app = app(&["first words here", "second words here", "third words here"]);
    assert!(!app.release_if_unused(), "nothing loaded yet");
    app.preload();
    assert_eq!((app.engines.loads, app.engines.loaded), (1, true));
    app.platform.now += QUARTER_HOUR - 1;
    assert!(!app.release_if_unused());
    dictate(&mut app);
    app.platform.now += QUARTER_HOUR - 1;
    assert!(!app.release_if_unused(), "dictating restarts the wait");
    app.platform.now += 1;
    assert!(app.release_if_unused());
    assert!(!app.engines.loaded);
    assert!(!app.release_if_unused());

    app.reload();
    assert_eq!(
        app.engines.loads, 1,
        "saving settings leaves an unloaded model unloaded"
    );
    dictate(&mut app);
    app.platform.now += QUARTER_HOUR - 1;
    app.reload();
    assert_eq!(app.engines.loads, 2, "a loaded model follows new settings");
    app.platform.now += 1;
    assert!(!app.release_if_unused(), "a reloaded model starts its wait again");

    set(&mut app, |s| s.speech.unload = Unload::Never);
    app.platform.now += 24 * 60 * 60_000;
    assert!(!app.release_if_unused());

    set(&mut app, |s| s.speech.unload = Unload::Immediately);
    app.handle(Event::Down(Bind::PushToTalk));
    assert!(!app.release_if_unused(), "never while dictating");
    app.platform.now += 2000;
    app.handle(Event::Up(Bind::PushToTalk));
    app.engines.busy = true;
    assert!(!app.release_if_unused(), "a piece still holds the model");
    app.engines.busy = false;
    assert!(app.release_if_unused());
    app.preload();
    assert_eq!(
        app.engines.loads, 2,
        "unloaded right after use is not loaded ahead of time"
    );
    assert!(!app.release_if_unused());
}

#[test]
fn changing_to_always_loads_a_cold_model_and_changing_back_releases_it() {
    let mut app = app(&[]);
    set(&mut app, |s| s.speech.unload = Unload::Immediately);
    app.preload();
    assert!(!app.engines.loaded);
    set(&mut app, |s| s.speech.unload = Unload::Never);
    app.reload();
    assert!(app.engines.loaded);
    set(&mut app, |s| s.speech.unload = Unload::Immediately);
    app.reload();
    assert!(!app.engines.loaded);
}

#[test]
fn speech_is_recognised_while_the_user_is_still_talking() {
    let mut app = app(&["first part", "and the second part"]);
    app.engines.asr.detects = true;
    app.platform.audio = [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat();
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 5000;
    app.handle(Event::Tick);
    assert_eq!(app.engines.asr.heard.len(), 1);
    assert_eq!(app.engines.asr.heard[0].0, 4000 * 16 + 4800);
    app.platform.now += 2000;
    app.handle(Event::Up(Bind::PushToTalk));
    assert_eq!(app.engines.asr.heard.len(), 2);
    assert_eq!(app.engines.asr.heard[1].3, "first part");
    assert_eq!(
        app.platform.log.last().unwrap(),
        "paste:First part and the second part. |Standard|usual delay"
    );
    assert_eq!(app.platform.saved[0].split(':').nth(1), Some("112000"));
    assert_eq!(app.store.last().unwrap().speech_ms, 6000);
}

#[test]
fn long_dictations_are_cleaned_up_while_the_user_is_still_talking() {
    let first = "so the plan for the launch is simple we finish the review on monday we fix whatever it finds on tuesday and wednesday and we ship on thursday morning if nothing else comes up before then and the build stays green.";
    let mut app = app(&[
        first,
        "and that is all for this week",
        first,
        "and that is all for this week",
    ]);
    set(&mut app, |s| s.rewrite.enabled = true);
    app.engines.asr.detects = true;
    app.engines.llm = Some(Scripted::new(vec![
        Ok("The plan is simple.".into()),
        Ok("That is all for this week.".into()),
        Ok("Shorter.".into()),
    ]));
    let audio = [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat();
    app.platform.audio = audio.clone();
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 5000;
    app.handle(Event::Tick);
    assert_eq!(app.engines.llm.as_ref().unwrap().seen.borrow().len(), 1);
    app.platform.now += 2000;
    app.handle(Event::Up(Bind::PushToTalk));
    assert_eq!(
        app.platform.log.last().unwrap(),
        "paste:The plan is simple. That is all for this week. |Standard|usual delay"
    );
    app.handle(Event::Down(Bind::Command));
    app.platform.now += 5000;
    app.handle(Event::Tick);
    assert_eq!(app.engines.asr.heard.len(), 3);
    assert_eq!(app.engines.llm.as_ref().unwrap().seen.borrow().len(), 2);
}

#[test]
fn a_release_or_a_cancel_never_waits_for_work_in_the_background() {
    let first = "so the plan for the launch is simple we finish the review on monday we fix whatever it finds on tuesday and wednesday and we ship on thursday morning if nothing else comes up before then and the build stays green.";
    let mut app = app(&[]);
    set(&mut app, |s| s.rewrite.enabled = true);
    let gate = Arc::new(Mutex::new(()));
    let mut fixed = Fixed::detecting(&[first, first, "and that is all for this week"]);
    fixed.gate = Some(gate.clone());
    app.engines.shared = Some(Shared::new(fixed));
    let llm = Sharing::new(vec![
        Ok("The plan is simple.".into()),
        Ok("That is all for this week.".into()),
    ]);
    app.engines.sharing = Some(llm.clone());
    app.platform.audio = [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat();
    let tick_until = |app: &mut Controller<Fake, Models>, done: &dyn Fn(&Controller<Fake, Models>) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(app) {
            assert!(Instant::now() < deadline, "timed out");
            std::thread::sleep(Duration::from_millis(1));
            app.handle(Event::Tick);
        }
    };

    let held = gate.lock().unwrap();
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 5000;
    app.handle(Event::Tick);
    app.handle(Event::Down(Bind::Cancel));
    app.handle(Event::Released);
    assert!(matches!(app.platform.bars.last(), Some(Bar::Notice { message, .. }) if message == "Dictation cancelled"));
    drop(held);

    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 5000;
    let model = llm.0.clone();
    let (ready, started) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        let _thinking = model.lock().unwrap();
        ready.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(100));
    });
    started.recv().unwrap();
    tick_until(&mut app, &|app| app.draft.cleaning());
    app.platform.now += 2000;
    app.handle(Event::Up(Bind::PushToTalk));
    holder.join().unwrap();
    assert_eq!(
        app.platform.log.last().unwrap(),
        "paste:The plan is simple. That is all for this week. |Standard|usual delay"
    );
    assert_eq!(llm.seen().len(), 2);
    let trace = app.store.last().unwrap().trace;
    let settle = trace.iter().find(|span| span.stage == Stage::Settle).unwrap();
    assert!(settle.at_ms >= 0);
    assert_eq!(trace.iter().filter(|span| span.stage == Stage::Model).count(), 2);
}

#[test]
fn the_first_recording_goes_by_the_last_saved_dictation() {
    let store = Store::memory();
    let mut slow = speechify_core::testing::dictation("an old one", "Slack", 1_800_000_000);
    slow.asr_ms = 30_000;
    slow.speech_model = "parakeet-unified-en-0.6b-Q8_0".into();
    store.add_dictation(&slow).unwrap();
    let mut app = app(&[]);
    let fresh = Controller::new(
        Fake::default(),
        Models {
            asr: Fixed::new(&[]),
            llm: None,
            shared: None,
            sharing: None,
            teacher_asr: Fixed::new(&[]),
            broken: None,
            warmed: 0,
            loads: 0,
            loaded: false,
            busy: false,
        },
        store,
    );
    assert_eq!(fresh.last_piece_recognition_ms, 30_000);
    assert_eq!(std::mem::take(&mut app.last_piece_recognition_ms), 0);
    let mut speech = speechify_core::settings::Settings::default().speech;
    assert!(matches_configured_speech_model(
        "parakeet-unified-en-0.6b-Q8_0",
        &speech
    ));
    assert!(!matches_configured_speech_model("whisper-large-v3-turbo-Q8_0", &speech));
    assert!(!matches_configured_speech_model("anything", &speech));
    speech.remote_url = "http://server".into();
    assert!(matches_configured_speech_model("whisper-large-v3-turbo", &speech));
    assert!(!matches_configured_speech_model("whisper-large-v3-turbo-Q8_0", &speech));
}

#[test]
fn a_slow_recogniser_makes_the_next_recordings_pieces_longer() {
    let mut app = app(&["slow", "next"]);
    app.engines.asr.detects = true;
    dictate(&mut app);
    app.last_piece_recognition_ms = app.last_piece_recognition_ms.max(30_000);
    set(&mut app, |s| s.speech.unload = Unload::Never);
    app.platform.audio = [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat();
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 5000;
    app.handle(Event::Tick);
    assert_eq!(app.engines.asr.heard.len(), 1);
    app.platform.now += 2000;
    app.handle(Event::Up(Bind::PushToTalk));
    assert_eq!(app.engines.asr.heard.len(), 2);
    assert!(app.last_piece_recognition_ms < 30_000);
    app.last_piece_recognition_ms = 30_000;
    set(&mut app, |s| s.speech.device = "cpu".into());
    app.engines.asr.answers = vec![Ok("faster".into())];
    app.handle(Event::Down(Bind::PushToTalk));
    assert_eq!(app.last_piece_recognition_ms, 0);
}

#[test]
fn listening_early_never_gets_in_the_way() {
    let mut app = app(&["cancelled words", "all of it"]);
    app.engines.asr.detects = true;
    app.platform.audio = [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat();
    app.engines.broken = Some("loading".into());
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 5000;
    app.handle(Event::Tick);
    assert!(app.engines.asr.heard.is_empty());
    app.engines.broken = None;
    app.handle(Event::Tick);
    assert_eq!(app.engines.asr.heard.len(), 1);
    app.handle(Event::Down(Bind::Cancel));
    app.handle(Event::Released);
    app.platform.audio = tone(3000, 0.3);
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 3000;
    app.handle(Event::Up(Bind::PushToTalk));
    assert_eq!(app.engines.asr.heard.len(), 2);
    assert_eq!(app.engines.asr.heard[1].3, "");
    assert_eq!(app.store.last().unwrap().raw, "all of it");
    app.handle(Event::Tick);
    assert_eq!(app.engines.asr.heard.len(), 2);
    app.engines.asr.detects = false;
    app.engines.asr.answers = vec![Ok("once".into())];
    app.platform.audio = [tone(4000, 0.3), vec![0.0; 16_000]].concat();
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 5000;
    app.handle(Event::Tick);
    assert!(!app.draft.live.listening());
    app.platform.now += 1000;
    app.handle(Event::Tick);
    app.handle(Event::Up(Bind::PushToTalk));
    assert_eq!(app.store.last().unwrap().raw, "once");
}

#[test]
fn a_modifier_only_press_chimes_as_soon_as_it_settles() {
    let mut app = app(&[]);
    set(&mut app, |s| s.mute_while_dictating = true);
    app.platform.now += 1000;
    app.handle_with_input_age(Event::Down(Bind::PushToTalk), crate::hotkey::SETTLE_MS);
    assert_eq!(app.platform.log, vec!["start:", "mute:true", "chime:Start"]);
    assert_eq!(
        app.platform.bars,
        vec![Bar::Listening {
            command: false,
            locked: false
        }]
    );
    app.handle(Event::Down(Bind::Cancel));
}

#[test]
fn a_modifier_only_hands_free_press_chimes_once_it_settles() {
    let mut app = app(&[]);
    set(&mut app, |s| s.hotkeys.hands_free = "Right Ctrl".into());
    app.handle(Event::Down(Bind::HandsFree));
    app.handle(Event::Up(Bind::HandsFree));
    app.platform.now += crate::hotkey::SETTLE_MS - 1;
    app.handle(Event::Tick);
    assert_eq!(app.platform.log, vec!["start:"]);
    app.platform.now += 1;
    app.handle(Event::Tick);
    assert_eq!(app.platform.log, vec!["start:", "chime:Start"]);
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Listening {
            command: false,
            locked: true
        }
    );
    app.handle(Event::Down(Bind::Cancel));
}

#[test]
fn a_tap_is_timed_from_its_keys_not_from_when_it_was_handled() {
    let mut app = app(&[]);
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 700;
    app.handle_with_input_age(Event::Up(Bind::PushToTalk), 600);
    assert_eq!(app.platform.log, vec!["start:"]);
    app.handle_with_input_age(Event::Down(Bind::PushToTalk), 450);
    assert_eq!(app.platform.log, vec!["start:", "chime:Start"]);
}

#[test]
fn a_tap_stays_quiet_and_a_double_tap_chimes_at_once() {
    let mut app = app(&[]);
    app.handle(Event::Down(Bind::PushToTalk));
    app.handle(Event::Up(Bind::PushToTalk));
    app.platform.now += crate::hotkey::SETTLE_MS;
    app.handle(Event::Tick);
    assert_eq!(app.platform.log, vec!["start:"]);
    assert!(app.platform.bars.is_empty());
    app.handle(Event::Down(Bind::PushToTalk));
    assert_eq!(app.platform.log, vec!["start:", "chime:Start"]);
    assert_eq!(
        app.platform.bars,
        vec![Bar::Listening {
            command: false,
            locked: true
        }]
    );
}

#[test]
fn hold_speak_release_pastes_and_records() {
    let mut app = app(&["hello team the build is green"]);
    dictate(&mut app);
    assert_eq!(
        app.platform.log,
        vec![
            "start:",
            "chime:Start",
            "stop",
            "chime:Stop",
            "paste:Hello team the build is green. |Standard|usual delay"
        ]
    );
    assert_eq!(
        app.platform.bars,
        vec![
            Bar::Listening {
                command: false,
                locked: false
            },
            Bar::Processing,
            Bar::Done { words: 6 }
        ]
    );
    assert_eq!(app.engines.warmed, 1);
    assert!(app.is_idle());
    let saved = app.store.last().unwrap();
    assert_eq!(
        (saved.app.as_str(), saved.outcome, saved.words),
        ("Slack", store::Outcome::Pasted, 6)
    );
    assert!(saved.audio.ends_with(".wav"));
    assert_eq!(app.platform.saved.len(), 1);
    let steps: Vec<Stage> = saved
        .trace
        .iter()
        .filter(|span| span.at_ms >= 0)
        .map(|span| span.stage)
        .collect();
    for stage in [Stage::Stop, Stage::Load, Stage::Speech, Stage::Cleanup, Stage::Paste] {
        assert!(steps.contains(&stage), "{stage:?} in {steps:?}");
    }
    assert_eq!(saved.trace.last().unwrap().stage, Stage::Paste);
}

#[test]
fn with_no_text_field_the_bar_offers_the_text_to_copy() {
    let mut app = app(&["note to self buy milk", "second try works"]);
    app.platform.focus = Some(Focus::NotEditable);
    dictate(&mut app);
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Card {
            text: "Note to self buy milk.".into(),
            message: "Select a text box first, then dictate".into()
        }
    );
    assert!(!app.platform.log.iter().any(|entry| entry.starts_with("paste")));
    assert_eq!(app.store.last().unwrap().outcome, store::Outcome::Copied);

    app.platform.focus = Some(Focus::Unknown);
    app.handle(Event::Down(Bind::PasteLast));
    app.handle(Event::Released);
    assert_eq!(
        app.platform.log.last().unwrap(),
        "paste:Note to self buy milk.|Standard|usual delay"
    );
    assert_eq!(app.store.last().unwrap().outcome, store::Outcome::Pasted);

    app.platform.paste_error = Some("The clipboard is busy".into());
    dictate(&mut app);
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Card {
            text: "Second try works.".into(),
            message: "The clipboard is busy".into()
        }
    );
}

#[test]
fn text_is_not_typed_into_an_app_the_user_switched_to() {
    let mut app = app(&["meeting moved to four", "second note here"]);
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 2000;
    app.platform.switched_to = Some(("WhatsApp", "whatsapp.exe"));
    app.handle(Event::Up(Bind::PushToTalk));
    assert!(!app.platform.log.iter().any(|entry| entry.starts_with("paste")));
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Card {
            text: "Meeting moved to four.".into(),
            message: "You switched away from Slack, so this was not typed".into()
        }
    );
    assert_eq!(app.store.last().unwrap().outcome, store::Outcome::Copied);
    app.handle(Event::Down(Bind::PasteLast));
    app.handle(Event::Released);
    assert!(app
        .platform
        .log
        .last()
        .unwrap()
        .starts_with("paste:Meeting moved to four."));
}

#[test]
fn apps_are_matched_by_process_or_by_name() {
    let target = |app: &str, process: &str| Target {
        app: app.into(),
        process: process.into(),
        title: "x".into(),
    };
    let recorded = target("Slack", "Slack.EXE");
    let focused = Target {
        title: "Different channel".into(),
        ..target("Slack", "slack.exe")
    };
    assert!(targets_share_application(&focused, &recorded));
    assert!(!targets_share_application(
        &target("Slack", "slack.exe"),
        &target("Slack", "teams.exe")
    ));
    assert!(targets_share_application(
        &target("Notes", ""),
        &target("notes", "notes.app")
    ));
    assert!(!targets_share_application(&target("Notes", ""), &target("Mail", "")));
    assert_eq!(app_name(&target("", "")), "that app");
}

#[test]
fn paste_and_copy_last_use_the_corrected_text() {
    let mut app = app(&["see you at for"]);
    dictate(&mut app);
    let last = app.store.last().unwrap();
    app.store.set_edited(last.id, "See you at four.").unwrap();
    app.handle(Event::Down(Bind::PasteLast));
    app.handle(Event::Released);
    assert!(app.platform.log.last().unwrap().starts_with("paste:See you at four."));
    app.handle(Event::Down(Bind::CopyLast));
    app.handle(Event::Released);
    assert_eq!(app.platform.log.last().unwrap(), "copy:See you at four.");
}

#[test]
fn retention_applies_without_waiting_for_a_dictation() {
    let mut app = app(&[]);
    let old = store::Dictation {
        audio: "old.wav".into(),
        created_at: 1_700_000_000,
        text: "old".into(),
        ..store::Dictation::default()
    };
    app.store.add_dictation(&old).unwrap();
    assert!(!app.apply_retention());
    assert_eq!(app.store.all().unwrap().len(), 1);
    set(&mut app, |s| s.retention = Retention::Day);
    assert!(app.apply_retention());
    assert!(app.store.all().unwrap().is_empty());
    assert!(!app.apply_retention());
    assert!(app.platform.log.contains(&"delete:old.wav".to_string()));
}

#[test]
fn copy_and_paste_last_with_and_without_history() {
    let mut app = app(&["first words spoken here"]);
    app.handle(Event::Down(Bind::CopyLast));
    app.handle(Event::Released);
    app.handle(Event::Down(Bind::PasteLast));
    app.handle(Event::Released);
    let messages: Vec<String> = app.platform.bars.iter().map(|bar| format!("{bar:?}")).collect();
    assert!(messages[0].contains("Nothing to copy yet") && messages[1].contains("Nothing to paste yet"));
    dictate(&mut app);
    app.handle(Event::Down(Bind::CopyLast));
    app.handle(Event::Released);
    assert_eq!(app.platform.log.last().unwrap(), "copy:First words spoken here.");
    assert!(format!("{:?}", app.platform.bars.last().unwrap()).contains("Copied your last dictation"));
    app.platform.copy_error = Some("The clipboard is busy".into());
    app.handle(Event::Down(Bind::CopyLast));
    app.handle(Event::Released);
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Notice {
            message: "The clipboard is busy".into(),
            error: true,
            undo: false
        }
    );
}

#[test]
fn cancel_then_undo_transcribes_the_kept_recording() {
    let mut app = app(&["this was nearly lost"]);
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 900;
    app.handle(Event::Tick);
    app.handle(Event::Down(Bind::Cancel));
    let cancelled = &app.store.attempts(1).unwrap()[0];
    assert_eq!(cancelled.ending, store::Ending::Cancelled);
    assert_eq!(cancelled.trace.last().unwrap().stage, Stage::Stop);
    assert_eq!(
        app.platform.bars[1..],
        [
            Bar::Idle,
            Bar::Notice {
                message: "Dictation cancelled".into(),
                error: false,
                undo: true
            }
        ]
    );
    assert!(app.store.last().is_none());
    app.handle(Event::Undo);
    assert!(app
        .platform
        .log
        .last()
        .unwrap()
        .starts_with("paste:This was nearly lost."));
    assert!(app.is_idle());
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 100;
    app.handle(Event::Up(Bind::PushToTalk));
    app.platform.now += 600;
    app.handle(Event::Tick);
    let before = app.platform.log.len();
    app.handle(Event::Undo);
    assert_eq!(app.platform.log.len(), before);
    assert_eq!(app.store.attempts(10).unwrap().len(), 1);
}

#[test]
fn silence_noise_and_failures_are_explained() {
    let mut app = app(&["[BLANK_AUDIO]"]);
    app.platform.audio = vec![0.0; 32_000];
    dictate(&mut app);
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Notice {
            message: "No speech heard. Is your microphone muted?".into(),
            error: true,
            undo: false
        }
    );
    app.platform.audio = tone(2000, 0.3);
    dictate(&mut app);
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Notice {
            message: "Didn't catch that".into(),
            error: false,
            undo: false
        }
    );

    app.engines.broken = Some("The speech model is still downloading".into());
    dictate(&mut app);
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Notice {
            message: "The speech model is still downloading".into(),
            error: true,
            undo: true
        }
    );
    assert_eq!(app.platform.log.last().unwrap(), "chime:Error");
    let attempts = app.store.attempts(10).unwrap();
    let endings: Vec<store::Ending> = attempts.iter().map(|attempt| attempt.ending).collect();
    assert_eq!(
        endings,
        [store::Ending::Failed, store::Ending::Nothing, store::Ending::Silent]
    );
    assert_eq!(attempts[0].error, "The speech model is still downloading");
    assert_eq!(attempts[2].duration_ms, 2000);
    let stages = |attempt: &store::Attempt| attempt.trace.iter().map(|span| span.stage).collect::<Vec<_>>();
    assert!(stages(&attempts[2]).contains(&Stage::Speech));
    assert!(stages(&attempts[1]).contains(&Stage::Piece));
    assert_eq!(stages(&attempts[0]), [Stage::Stop]);
    app.engines.broken = None;
    app.engines.asr = Fixed::new(&["now it works fine"]);
    app.handle(Event::Undo);
    assert!(app.platform.log.last().unwrap().starts_with("paste:Now it works fine."));

    app.platform.mic_error = Some("No microphone found".into());
    app.handle(Event::Down(Bind::PushToTalk));
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Notice {
            message: "No microphone found".into(),
            error: true,
            undo: false
        }
    );
    assert!(app.is_idle());
}

#[test]
fn settings_shape_the_session() {
    let mut app = app(&["search for flights press enter", "quiet one"]);
    set(&mut app, |s| {
        s.sounds = false;
        s.mute_while_dictating = true;
        s.press_enter = true;
        s.microphone = "USB Mic".into();
        s.keep_audio = false;
    });
    dictate(&mut app);
    assert_eq!(
        app.platform.log,
        vec![
            "start:USB Mic",
            "mute:true",
            "stop",
            "mute:false",
            "paste:Search for flights. |Standard|usual delay",
            "enter"
        ]
    );
    assert_eq!(app.store.last().unwrap().audio, "");

    app.engines.asr = Fixed::new(&["press enter", "quiet one"]);
    dictate(&mut app);
    assert_eq!(app.platform.log.last().unwrap(), "enter");
    assert!(!app.platform.log[6..].iter().any(|entry| entry.starts_with("paste")));

    set(&mut app, |s| s.retention = Retention::Never);
    dictate(&mut app);
    assert!(app.store.all().unwrap().is_empty());
    app.platform.audio = vec![0.0; 32_000];
    dictate(&mut app);
    assert!(app.store.attempts(10).unwrap().is_empty());
}

#[test]
fn retention_removes_old_recordings_and_survives_a_full_disk() {
    let mut app = app(&["fresh words today", "more words"]);
    let old = store::Dictation {
        audio: "old.wav".into(),
        created_at: 1_700_000_000,
        text: "old".into(),
        ..store::Dictation::default()
    };
    app.store.add_dictation(&old).unwrap();
    app.store
        .add_attempt(&store::Attempt {
            created_at: 1_700_000_000,
            ..store::Attempt::default()
        })
        .unwrap();
    set(&mut app, |s| s.retention = Retention::Day);
    dictate(&mut app);
    assert!(app.platform.log.contains(&"delete:old.wav".to_string()));
    assert!(app.store.attempts(10).unwrap().is_empty());
    app.platform.save_fails = true;
    dictate(&mut app);
    assert_eq!(app.store.last().unwrap().audio, "");
}

#[test]
fn hands_free_notices_and_limits() {
    let mut app = app(&["long talk"]);
    app.handle(Event::BarClick);
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Listening {
            command: false,
            locked: true
        }
    );
    app.platform.now += crate::session::WARN_MS;
    app.handle(Event::Tick);
    assert!(format!("{:?}", app.platform.bars.last().unwrap()).contains("One minute left"));
    app.platform.now += 60_000;
    app.handle(Event::Tick);
    assert!(app
        .platform
        .bars
        .iter()
        .any(|bar| format!("{bar:?}").contains("20-minute limit")));
    assert!(app.is_idle());
}

#[test]
fn command_mode_sends_the_selection_to_the_model() {
    let mut app = app(&["make it formal"]);
    app.engines.llm = Some(Scripted::new(vec![Ok("Selected words, formally.".into())]));
    app.handle(Event::Down(Bind::Command));
    app.platform.now += 400;
    app.handle(Event::Tick);
    assert_eq!(
        app.platform.bars.last().unwrap(),
        &Bar::Listening {
            command: true,
            locked: false
        }
    );
    app.platform.now += 1100;
    app.handle(Event::Up(Bind::Command));
    assert_eq!(
        app.platform.log.last().unwrap(),
        "paste:Selected words, formally.|Standard|usual delay"
    );
    assert!(app.engines.llm.as_ref().unwrap().seen.borrow()[0]
        .1
        .contains("selected words"));
    assert!(app.store.last().unwrap().command);
}

#[test]
fn controller_skips_a_failing_rewriter_and_resets_on_settings_changes() {
    let raw = "please send the report to the team tomorrow";
    let mut app = app(&[raw, raw, raw, raw, raw, raw, raw]);
    set(&mut app, |s| s.rewrite.enabled = true);
    app.engines.llm = Some(Scripted::new(vec![
        Err("timeout".into()),
        Err("timeout".into()),
        Ok("Please send the report to the team tomorrow.".into()),
        Err("timeout".into()),
        Err("timeout".into()),
        Ok("Please send the report to the team tomorrow.".into()),
    ]));
    dictate(&mut app);
    assert_eq!(app.rewrite_retry_at_ms(), None);
    dictate(&mut app);
    let retry = app.rewrite_retry_at_ms().unwrap();
    dictate(&mut app);
    assert_eq!(app.engines.llm.as_ref().unwrap().seen.borrow().len(), 2);
    assert!(!app.store.last().unwrap().rewritten);
    app.platform.now = retry;
    assert_eq!(app.rewrite_retry_at_ms(), None);
    dictate(&mut app);
    assert!(app.store.last().unwrap().rewritten);
    dictate(&mut app);
    dictate(&mut app);
    assert!(app.rewrite_retry_at_ms().is_some());
    set(&mut app, |s| s.rewrite.model = "replacement model".into());
    dictate(&mut app);
    assert!(app.store.last().unwrap().rewritten);
    assert_eq!(app.rewrite_retry_at_ms(), None);
}

#[test]
fn busy_notice_reaches_the_bar() {
    let mut app = app(&[]);
    app.session.handle(Event::Down(Bind::HandsFree), 0);
    app.session.handle(Event::BarClick, 5000);
    app.platform.now = 6000;
    app.handle(Event::Down(Bind::PushToTalk));
    assert_eq!(
        app.platform.bars,
        vec![Bar::Notice {
            message: "Still working on your last dictation".into(),
            error: false,
            undo: false
        }]
    );
    assert!(!app.is_idle());
    assert!(app.review_if_due(true, &|| true).is_none());
}

#[test]
fn the_nightly_review_runs_when_due() {
    let mut app = app(&["ask sumit about the launch plan", "tell sumit it shipped on time"]);
    dictate(&mut app);
    dictate(&mut app);
    app.engines.teacher_asr = Fixed::new(&["Ask Sumedh about the launch plan.", "Tell Sumedh it shipped on time."]);
    let report = app.review_if_due(false, &|| true).unwrap().unwrap();
    assert_eq!(report.reviewed, 2);
    assert_eq!(report.learned.len(), 1);
    assert_eq!(app.store.dictionary().unwrap()[0].term, "Sumedh");
    assert!(app.store.get("teacher_last_report").unwrap().contains("\"reviewed\":2"));
    assert!(app.review_if_due(false, &|| true).is_none());
    assert_eq!(
        app.review_if_due(true, &|| true).unwrap().unwrap(),
        teacher::Report::default()
    );

    app.engines.asr = Fixed::new(&["another one for tonight"]);
    dictate(&mut app);
    app.engines.broken = Some("The teacher model is not downloaded".into());
    assert_eq!(
        app.review_if_due(true, &|| true).unwrap().unwrap_err(),
        "The teacher model is not downloaded"
    );
    set(&mut app, |s| s.retention = Retention::Never);
    assert!(app.review_if_due(true, &|| true).is_none());
}

#[test]
fn command_retry_uses_the_original_selection() {
    let mut app = app(&["make it formal", "make it formal"]);
    app.platform.selected = Some("the original selection".into());
    app.engines.llm = Some(Scripted::new(vec![
        Err("server unavailable".into()),
        Ok("Original selection, formally.".into()),
    ]));
    app.handle(Event::Down(Bind::Command));
    app.platform.now += 1500;
    app.handle(Event::Up(Bind::Command));
    app.platform.selected = Some("different selected words".into());
    app.handle(Event::Undo);
    let seen = app.engines.llm.as_ref().unwrap().seen.borrow();
    assert_eq!(seen.len(), 2);
    for (_, user) in seen.iter() {
        assert!(user.contains("the original selection"));
        assert!(!user.contains("different selected words"));
    }
    assert_eq!(app.platform.selection_reads, 1);
    assert_eq!(app.store.last().unwrap().text, "Original selection, formally.");
}

#[test]
fn cancelled_commands_keep_the_selection_for_undo() {
    let mut app = app(&["make it formal"]);
    app.engines.llm = Some(Scripted::new(vec![Ok("Original selection, formally.".into())]));
    app.platform.selected = Some("original selection".into());
    app.handle(Event::Down(Bind::Command));
    app.platform.now += 1000;
    app.handle(Event::BarCancel);
    app.platform.selected = Some(String::new());
    app.handle(Event::Undo);
    assert_eq!(app.platform.selection_reads, 1);
    assert!(app.engines.llm.as_ref().unwrap().seen.borrow()[0]
        .1
        .contains("original selection"));
}

#[test]
fn retrying_a_silent_recording_keeps_what_is_known_of_the_recognisers_speed() {
    let mut app = app(&[]);
    app.platform.audio = vec![0.0; 32_000];
    app.handle(Event::Down(Bind::PushToTalk));
    app.platform.now += 2000;
    app.last_piece_recognition_ms = 5000;
    app.handle(Event::BarCancel);
    app.handle(Event::Undo);
    assert!(app.engines.asr.heard.is_empty());
    assert_eq!(app.last_piece_recognition_ms, 5000);
}

#[test]
fn failed_history_insert_deletes_audio_and_preserves_delivery_status() {
    for pasted in [true, false] {
        let mut app = app(&["please save these dictated words"]);
        let path = speechify_core::testing::temp_dir("failed-history").join("history.db");
        app.store = Store::open(&path).unwrap();
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TRIGGER fail_insert BEFORE INSERT ON dictations BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
        if !pasted {
            app.platform.focus = Some(Focus::NotEditable);
        }
        dictate(&mut app);
        assert!(app.store.all().unwrap().is_empty());
        assert_eq!(app.platform.saved.len(), 1);
        let name = app.platform.saved[0].split(':').next().unwrap();
        assert!(app.platform.log.contains(&format!("delete:{name}")));
        let bar = app.platform.bars.last().unwrap();
        if pasted {
            assert!(matches!(bar, Bar::Notice { message, error: true, undo: false }
                    if message.contains("Text pasted") && message.contains("disk full")));
        } else {
            assert!(matches!(bar, Bar::Card { text, message }
                    if text == "Please save these dictated words." && message.contains("disk full")));
        }
    }
}

#[test]
fn never_retention_prunes_existing_history_and_recordings() {
    let mut app = app(&["previous recording", "private recording"]);
    dictate(&mut app);
    let audio = app.store.last().unwrap().audio;
    set(&mut app, |s| s.retention = Retention::Never);
    dictate(&mut app);
    assert!(app.store.all().unwrap().is_empty());
    assert!(app.platform.log.contains(&format!("delete:{audio}")));
    assert_eq!(app.platform.saved.len(), 1);
}

#[test]
fn interrupted_teacher_review_remains_due_the_same_day() {
    use std::cell::Cell;
    let mut app = app(&["first recording for review", "second recording for review"]);
    dictate(&mut app);
    dictate(&mut app);
    app.engines.teacher_asr = Fixed::new(&["first recording for review", "second recording for review"]);
    let polls = Cell::new(0);
    let first = app
        .review_if_due(false, &|| {
            let n = polls.get();
            polls.set(n + 1);
            n == 0
        })
        .unwrap()
        .unwrap();
    assert_eq!(first.reviewed, 1);
    assert!(app.store.get("teacher_last_run").is_none());
    assert_eq!(app.store.pending_review(10).unwrap().len(), 1);
    assert_eq!(app.review_if_due(false, &|| true).unwrap().unwrap().reviewed, 1);
    assert!(app.store.get("teacher_last_run").is_some());
}
