use crate::session::{Effect, Event, Notice, Session};
use serde::Serialize;
use speechify_core::asr::{Hint, Recognizer};
use speechify_core::audio::Chime;
use speechify_core::context::{categorize, restore_delay_ms, Os, PasteKeys, Target};
use speechify_core::live::Live;
use speechify_core::llm::Rewriter;
use speechify_core::pipeline::{self, Destination, Draft, Outcome, Request, RewriteCircuit};
use speechify_core::settings::{Retention, Settings, Unload};
use speechify_core::store::{self, Clock, Store};
use speechify_core::trace::{Stage, Timed};
use speechify_core::{teacher, Result};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Editable,
    NotEditable,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Bar {
    Idle,
    Listening { command: bool, locked: bool },
    Processing,
    Done { words: u32 },
    Card { text: String, message: String },
    Notice { message: String, error: bool, undo: bool },
}

pub trait Platform {
    fn start_capture(&mut self, microphone: &str) -> Result<()>;
    /// Stops recording and returns 16 kHz mono samples.
    fn stop_capture(&mut self) -> Vec<f32>;
    /// The 16 kHz mono samples recorded so far, from sample `from` on,
    /// without stopping. The samples are those `stop_capture` will return.
    fn recorded(&mut self, from: usize) -> Vec<f32>;
    fn target(&mut self) -> Target;
    fn focus(&mut self) -> Focus;
    fn selection(&mut self) -> String;
    fn paste(&mut self, text: &str, keys: PasteKeys, restore_ms: u64) -> Result<()>;
    fn copy(&mut self, text: &str) -> Result<()>;
    fn press_enter(&mut self);
    fn chime(&mut self, chime: Chime);
    fn mute(&mut self, on: bool);
    fn show(&mut self, bar: Bar);
    fn save_audio(&mut self, name: &str, samples: &[f32]) -> Result<()>;
    fn load_audio(&self, name: &str) -> Result<Vec<f32>>;
    fn delete_audio(&mut self, name: &str);
    fn clock(&self) -> Clock;
    fn monotonic_ms(&self) -> u64;
}

pub trait Engines {
    fn everyday(&mut self, settings: &Settings) -> Result<(&mut dyn Recognizer, Option<&dyn Rewriter>)>;
    fn teacher(&mut self, settings: &Settings) -> Result<(&mut dyn Recognizer, Option<&dyn Rewriter>)>;
    fn warm(&mut self, settings: &Settings);
    fn preload(&mut self, settings: &Settings);
    fn standby(&mut self, settings: &Settings);
    fn release(&mut self) -> bool;
}

fn targets_share_application(focused: &Target, recorded: &Target) -> bool {
    if !focused.process.is_empty() && !recorded.process.is_empty() {
        focused.process.eq_ignore_ascii_case(&recorded.process)
    } else {
        focused.app.eq_ignore_ascii_case(&recorded.app)
    }
}

fn matches_configured_speech_model(recorded_model: &str, speech_settings: &speechify_core::settings::Speech) -> bool {
    if speech_settings.remote_url.trim().is_empty() {
        let local_model = speechify_core::catalog::dictation();
        recorded_model.starts_with(&local_model.id)
    } else {
        recorded_model == speech_settings.remote_model
    }
}

fn app_name(target: &Target) -> &str {
    if target.app.is_empty() {
        "that app"
    } else {
        &target.app
    }
}

pub struct Controller<P: Platform, E: Engines> {
    // Field order makes the draft cancel pending work before the engines are dropped.
    draft: Draft,
    platform: P,
    pub engines: E,
    pub(crate) store: Store,
    session: Session,
    target: Target,
    command: bool,
    retry_recording: Option<(Vec<f32>, Target, bool, String)>,
    muted: bool,
    /// A recording started by a modifier-only shortcut, which may still be a
    /// quick tap until this time (`SETTLE_MS` after the press): its chime,
    /// mute and Listening bar are held back until then, and for good if it
    /// was a tap waiting for a second press.
    deferred_feedback: Option<(u64, Option<Bar>)>,
    last_piece_recognition_ms: u64,
    timed_speech_settings: speechify_core::settings::Speech,
    rewrite_circuit: RewriteCircuit,
    rewrite_settings: speechify_core::settings::Rewrite,
    used_ms: Option<u64>,
}

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(crate) fn new(platform: P, engines: E, store: Store) -> Self {
        let rewrite_settings = store.settings().rewrite;
        // Until a piece has been timed, the last dictation says how slow the
        // recogniser is, so even the first recording cannot block for long.
        let speech_settings = store.settings().speech;
        let last_piece_recognition_ms = store
            .last()
            .filter(|dictation| matches_configured_speech_model(&dictation.speech_model, &speech_settings))
            .map_or(0, |last| last.asr_ms as u64);
        Self {
            platform,
            engines,
            store,
            session: Session::new(),
            target: Target::default(),
            command: false,
            retry_recording: None,
            muted: false,
            deferred_feedback: None,
            draft: Draft::default(),
            last_piece_recognition_ms,
            timed_speech_settings: speech_settings,
            rewrite_circuit: RewriteCircuit::default(),
            rewrite_settings,
            used_ms: None,
        }
    }

    pub fn settings(&self) -> Settings {
        self.store.settings()
    }

    pub fn is_idle(&self) -> bool {
        !self.session.is_recording() && !self.session.is_busy()
    }

    pub fn rewrite_retry_at_ms(&self) -> Option<u64> {
        self.rewrite_circuit
            .cooling(self.platform.monotonic_ms())
            .then_some(self.rewrite_circuit.retry_at_ms)
    }

    fn sync_rewrite_settings(&mut self, settings: &Settings) {
        if self.rewrite_settings != settings.rewrite {
            self.rewrite_circuit = RewriteCircuit::default();
            self.rewrite_settings = settings.rewrite.clone();
        }
    }

    fn notice(&mut self, message: &str, error: bool, undo: bool) {
        self.platform.show(Bar::Notice {
            message: message.into(),
            error,
            undo,
        });
    }

    fn unmute(&mut self) {
        if self.muted {
            self.platform.mute(false);
            self.muted = false;
        }
    }

    pub fn handle(&mut self, event: Event) {
        self.handle_with_input_age(event, 0);
    }

    pub fn handle_with_input_age(&mut self, event: Event, input_age_ms: u64) {
        let settings = self.store.settings();
        let defer_feedback = matches!(event, Event::Down(bind) if bind.is_modifier_only(&settings.hotkeys));
        let mut started = false;
        let at = self.platform.monotonic_ms().saturating_sub(input_age_ms);
        for effect in self.session.handle(event, at) {
            match effect {
                Effect::Start => {
                    if !self.start(&settings, defer_feedback, at) {
                        break;
                    }
                    started = defer_feedback;
                }
                Effect::Mode { command, locked } => {
                    self.command = command;
                    let bar = Bar::Listening { command, locked };
                    match &mut self.deferred_feedback {
                        Some((_, held)) if !locked || started => *held = Some(bar),
                        _ => self.apply_recording_feedback(&settings, Some(bar)),
                    }
                }
                Effect::Stop { command } => {
                    let released = Instant::now();
                    self.apply_recording_feedback(&settings, None);
                    let audio = self.platform.stop_capture();
                    self.unmute();
                    if settings.sounds {
                        self.platform.chime(Chime::Stop);
                    }
                    let target = self.target.clone();
                    let selection = if command { self.platform.selection() } else { String::new() };
                    let mut draft = std::mem::take(&mut self.draft);
                    draft.released = Some(released);
                    draft.mark(Timed::since(Stage::Stop, released));
                    self.process(&settings, audio, draft, target, command, selection);
                    self.session.handle(Event::Finished, self.platform.monotonic_ms());
                }
                Effect::Discard { keep } => {
                    self.deferred_feedback = None;
                    let released = Instant::now();
                    let audio = self.platform.stop_capture();
                    let mut draft = std::mem::take(&mut self.draft);
                    draft.released = Some(released);
                    draft.mark(Timed::since(Stage::Stop, released));
                    if keep {
                        self.note(
                            &settings,
                            &mut draft,
                            store::Ending::Cancelled,
                            String::new(),
                            audio.len(),
                        );
                    }
                    self.unmute();
                    self.retry_recording = keep.then(|| {
                        let selection = if self.command { self.platform.selection() } else { String::new() };
                        (audio, self.target.clone(), self.command, selection)
                    });
                    self.platform.show(Bar::Idle);
                }
                Effect::Retry => {
                    if let Some((audio, target, command, selection)) = self.retry_recording.take() {
                        let draft = Draft::new(Live::with_previous_recognition_time(self.last_piece_recognition_ms));
                        self.process(&settings, audio, draft, target, command, selection);
                    }
                    self.session.handle(Event::Finished, self.platform.monotonic_ms());
                }
                Effect::PasteLast => self.paste_last(),
                Effect::CopyLast => self.copy_last(),
                Effect::Notice(Notice::StillProcessing) => {
                    self.notice("Still working on your last dictation", false, false)
                }
                Effect::Notice(Notice::LimitWarning) => {
                    self.notice("One minute left: dictations can be up to 20 minutes", false, false)
                }
                Effect::Notice(Notice::LimitReached) => {
                    self.notice("Reached the 20-minute limit; transcribing what you said", false, false)
                }
                Effect::Notice(Notice::Cancelled) => self.notice("Dictation cancelled", false, true),
            }
        }
        if self.session.is_recording()
            && !self.session.awaits_tap()
            && self
                .deferred_feedback
                .as_ref()
                .is_some_and(|(until, _)| self.platform.monotonic_ms() >= *until)
        {
            self.apply_recording_feedback(&settings, None);
        }
        if event == Event::Tick && self.session.is_recording() {
            self.listen(&settings);
        }
    }

    /// Recognises what has been said so far, up to the last pause, and
    /// cleans up finished sentences, so that little is left to do when the
    /// recording stops. A failure here costs nothing: that audio is
    /// recognised again when the recording ends.
    fn listen(&mut self, settings: &Settings) {
        if !self.draft.live.listening() {
            return;
        }
        let pending = self.platform.recorded(self.draft.live.consumed_samples());
        self.sync_rewrite_settings(settings);
        self.used_ms = Some(self.platform.monotonic_ms());
        let Ok((recognizer, rewriter)) = self.engines.everyday(settings) else { return };
        let vocabulary = self.store.vocabulary();
        let hint = Hint {
            language: &settings.speech.language,
            vocabulary: &vocabulary,
            previous: "",
        };
        let advanced = matches!(self.draft.live.advance(&pending, recognizer, &hint), Ok(true));
        if self.command || !(advanced || self.draft.cleaning()) {
            return;
        }
        let into = Destination {
            target: &self.target,
            category: categorize(&self.target, &self.store.rules()),
            settings,
            store: &self.store,
            rewriter,
        };
        let now_ms = self.platform.monotonic_ms();
        self.draft.clean(&into, (&mut self.rewrite_circuit, now_ms));
    }

    fn apply_recording_feedback(&mut self, settings: &Settings, bar: Option<Bar>) {
        let mut bar = bar;
        if let Some((_, held)) = self.deferred_feedback.take() {
            if settings.mute_while_dictating {
                self.platform.mute(true);
                self.muted = true;
            }
            if settings.sounds {
                self.platform.chime(Chime::Start);
            }
            bar = bar.or(held);
        }
        if let Some(bar) = bar {
            self.platform.show(bar);
        }
    }

    fn start(&mut self, settings: &Settings, defer_feedback: bool, at: u64) -> bool {
        // Remember where the text is headed before the bar or anything else can take focus.
        self.target = self.platform.target();
        self.timed_speech_settings.unload = settings.speech.unload;
        if self.timed_speech_settings != settings.speech {
            self.last_piece_recognition_ms = 0;
            self.timed_speech_settings = settings.speech.clone();
        }
        self.draft = Draft::new(Live::with_previous_recognition_time(self.last_piece_recognition_ms));
        if let Err(error) = self.platform.start_capture(&settings.microphone) {
            self.session = Session::new();
            self.platform.chime(Chime::Error);
            self.notice(&error, true, false);
            return false;
        }
        self.deferred_feedback = Some((at + crate::hotkey::SETTLE_MS, None));
        if !defer_feedback {
            self.apply_recording_feedback(settings, None);
        }
        self.sync_rewrite_settings(settings);
        let mut warm = settings.clone();
        warm.rewrite.enabled &= !self.rewrite_circuit.cooling(self.platform.monotonic_ms()) || self.command;
        self.engines.warm(&warm);
        true
    }

    fn process(
        &mut self,
        settings: &Settings,
        audio: Vec<f32>,
        mut draft: Draft,
        target: Target,
        command: bool,
        selection: String,
    ) {
        let released = *draft.released.get_or_insert_with(Instant::now);
        self.platform.show(Bar::Processing);
        let clock = self.platform.clock();
        let request = Request {
            audio: &audio,
            target: target.clone(),
            command,
            selection: &selection,
            clock,
        };
        self.sync_rewrite_settings(settings);
        let now_ms = self.platform.monotonic_ms();
        let mut active = settings.clone();
        active.rewrite.enabled &= !self.rewrite_circuit.cooling(now_ms) || command;
        let loading = Instant::now();
        let outcome = self.engines.everyday(&active).and_then(|(recognizer, rewriter)| {
            draft.mark(Timed::since(Stage::Load, loading));
            pipeline::run_live(
                &request,
                &mut draft,
                &active,
                &self.store,
                recognizer,
                rewriter,
                (&mut self.rewrite_circuit, now_ms),
            )
        });
        // The last speech actually recognised says how slow the recogniser
        // is; a silent ending says nothing and leaves the measure as it was.
        self.last_piece_recognition_ms = draft.live.last_recognition_ms();
        self.used_ms = Some(self.platform.monotonic_ms());
        let ending = match &outcome {
            Ok(Outcome::Silent) => Some((store::Ending::Silent, String::new())),
            Ok(Outcome::Nothing) => Some((store::Ending::Nothing, String::new())),
            Err(error) => Some((store::Ending::Failed, error.clone())),
            Ok(Outcome::Text { .. }) => None,
        };
        if let Some((ending, error)) = ending {
            self.note(settings, &mut draft, ending, error, audio.len());
        }
        match outcome {
            Ok(Outcome::Silent) => self.notice("No speech heard. Is your microphone muted?", true, false),
            Ok(Outcome::Nothing) => self.notice("Didn't catch that", false, false),
            Ok(Outcome::Text {
                paste,
                mut record,
                press_enter,
            }) => {
                let pasting = Instant::now();
                let pasted = self.deliver(&paste, &target, press_enter);
                record.trace.push(Timed::since(Stage::Paste, pasting).at(released));
                record.outcome = if pasted { store::Outcome::Pasted } else { store::Outcome::Copied };
                let typed = !record.text.is_empty();
                let saved = if typed { self.remember(settings, &mut record, &audio, clock) } else { Ok(false) };
                if let Err(error) = saved {
                    if pasted {
                        self.notice(
                            &format!("Text pasted, but history could not be saved: {error}"),
                            true,
                            false,
                        );
                    } else {
                        self.platform.show(Bar::Card {
                            text: paste.trim_end().into(),
                            message: format!("History could not be saved: {error}. Copy your text here."),
                        });
                    }
                } else if pasted {
                    self.platform.show(Bar::Done { words: record.words });
                }
            }
            Err(error) => {
                if settings.sounds {
                    self.platform.chime(Chime::Error);
                }
                self.retry_recording = Some((audio, target, command, selection));
                self.session.offer_undo();
                self.notice(&error, true, true);
            }
        }
    }

    fn note(&mut self, settings: &Settings, draft: &mut Draft, ending: store::Ending, error: String, samples: usize) {
        if settings.retention == Retention::Never {
            return;
        }
        let clock = self.platform.clock();
        let _ = self.store.prune_attempts(settings.retention, clock);
        let _ = self.store.add_attempt(&store::Attempt {
            created_at: clock.now,
            offset_min: clock.offset_min,
            ending,
            duration_ms: (samples as u64 * 1000 / speechify_core::audio::RATE as u64) as u32,
            error,
            trace: draft.trace(Instant::now()),
            ..store::Attempt::default()
        });
    }

    fn deliver(&mut self, text: &str, target: &Target, press_enter: bool) -> bool {
        let category = categorize(target, &self.store.rules());
        let os = Os::current();
        let shown = text.trim_end().to_string();
        if !text.is_empty() {
            if !targets_share_application(&self.platform.target(), target) {
                self.platform.show(Bar::Card {
                    text: shown,
                    message: format!("You switched away from {}, so this was not typed", app_name(target)),
                });
                return false;
            }
            if self.platform.focus() == Focus::NotEditable {
                self.platform.show(Bar::Card {
                    text: shown,
                    message: "Select a text box first, then dictate".into(),
                });
                return false;
            }
            if let Err(error) = self
                .platform
                .paste(text, category.paste_keys(os), restore_delay_ms(target, os))
            {
                self.platform.show(Bar::Card {
                    text: shown,
                    message: error,
                });
                return false;
            }
        }
        if press_enter {
            self.platform.press_enter();
        }
        true
    }

    fn remember(
        &mut self,
        settings: &Settings,
        record: &mut store::Dictation,
        audio: &[f32],
        clock: Clock,
    ) -> Result<bool> {
        for stale in self.store.prune(settings.retention, clock)? {
            self.platform.delete_audio(&stale);
        }
        if settings.retention == Retention::Never {
            return Ok(false);
        }
        if settings.keep_audio {
            let name = format!("{}-{}.wav", clock.now, self.platform.monotonic_ms() % 100_000);
            // The whole recording is kept: the nightly review finds the
            // speech again itself, and quiet speech must not be cut here.
            if self.platform.save_audio(&name, audio).is_ok() {
                record.audio = name;
            }
        }
        if let Err(error) = self.store.add_dictation(record) {
            if !record.audio.is_empty() {
                self.platform.delete_audio(&record.audio);
            }
            return Err(error);
        }
        Ok(true)
    }

    fn paste_last(&mut self) {
        let Some(last) = self.store.last() else {
            return self.notice("Nothing to paste yet", false, false);
        };
        let target = self.platform.target();
        if self.deliver(last.edited.as_deref().unwrap_or(&last.text), &target, false) {
            let _ = self.store.set_outcome(last.id, store::Outcome::Pasted);
        }
    }

    fn copy_last(&mut self) {
        let copied = self
            .store
            .last()
            .map(|last| self.platform.copy(last.edited.as_deref().unwrap_or(&last.text)));
        match copied {
            Some(Ok(())) => self.notice("Copied your last dictation", false, false),
            Some(Err(error)) => self.notice(&error, true, false),
            None => self.notice("Nothing to copy yet", false, false),
        }
    }

    pub fn preload(&mut self) {
        self.prepare_speech(true);
    }

    pub fn reload(&mut self) {
        self.prepare_speech(self.used_ms.is_some());
    }

    fn prepare_speech(&mut self, load_if_timed: bool) {
        let settings = self.store.settings();
        let unload = settings.speech.unload;
        if unload == Unload::Never || (load_if_timed && unload != Unload::Immediately) {
            self.engines.preload(&settings);
            self.used_ms = Some(self.platform.monotonic_ms());
        } else {
            self.release_if_unused();
            self.engines.standby(&settings);
        }
    }

    pub fn release_if_unused(&mut self) -> bool {
        let Some(used) = self.used_ms else { return false };
        let Some(keep) = self.store.settings().speech.unload.after_ms() else { return false };
        if !self.is_idle() || self.platform.monotonic_ms().saturating_sub(used) < keep || !self.engines.release() {
            return false;
        }
        self.used_ms = None;
        true
    }

    pub fn apply_retention(&mut self) -> bool {
        let settings = self.store.settings();
        let _ = self.store.prune_attempts(settings.retention, self.platform.clock());
        let expired = self
            .store
            .expired(settings.retention, self.platform.clock())
            .unwrap_or_default();
        if expired.is_empty() {
            return false;
        }
        for stale in self.store.delete_dictations(Some(&expired)).unwrap_or_default() {
            self.platform.delete_audio(&stale);
        }
        true
    }

    /// Runs the nightly review if it is due and the app is idle. Returns the
    /// report when a review ran. `keep_going` lets the shell stop it the
    /// moment the user wants to dictate.
    pub fn review_if_due(&mut self, force: bool, keep_going: &dyn Fn() -> bool) -> Option<Result<teacher::Report>> {
        let settings = self.store.settings();
        let clock = self.platform.clock();
        let last_run = crate::review::last_run(&self.store);
        if !self.is_idle()
            || settings.retention == Retention::Never
            || !(force || teacher::due(&settings, last_run, clock))
        {
            return None;
        }
        if self.store.pending_review(1).unwrap_or_default().is_empty() {
            crate::review::finished(&self.store, clock.now);
            return Some(Ok(teacher::Report::default()));
        }
        let platform = &self.platform;
        let result = self.engines.teacher(&settings).and_then(|(recognizer, rewriter)| {
            teacher::review(
                &self.store,
                &settings,
                recognizer,
                rewriter,
                &|name| platform.load_audio(name),
                clock,
                keep_going,
            )
        });
        if let Ok(report) = &result {
            if keep_going() {
                crate::review::finished(&self.store, clock.now);
            }
            crate::review::save_report(&self.store, report);
        }
        Some(result)
    }
}

#[cfg(test)]
#[path = "../tests/unit/app.rs"]
mod tests;
