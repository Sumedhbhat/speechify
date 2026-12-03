//! The dictation controller: what happens when a shortcut is pressed.
//!
//! It owns the session state machine and drives the pipeline, and reaches
//! the outside world only through `Platform` and `Engines`, so the whole
//! behaviour of the app is tested here without a microphone or a screen.

use crate::session::{Effect, Event, Notice, Session};
use serde::Serialize;
use speechify_core::asr::{Hint, Recognizer};
use speechify_core::audio::Chime;
use speechify_core::context::{categorize, restore_delay_ms, Os, PasteKeys, Target};
use speechify_core::live::Live;
use speechify_core::llm::Rewriter;
use speechify_core::pipeline::{self, Destination, Draft, Outcome, Request, RewriteCircuit};
use speechify_core::settings::{Retention, Settings};
use speechify_core::store::{self, Clock, Store};
use speechify_core::trace::{Stage, Timed};
use speechify_core::{teacher, Result};
use std::time::Instant;

/// Whether the focused control accepts typed text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Editable,
    /// Something is focused, but it is not a text field.
    NotEditable,
    /// The platform cannot tell; pasting is attempted.
    Unknown,
}

/// What the floating bar shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Bar {
    Idle,
    Listening {
        command: bool,
        locked: bool,
    },
    Processing,
    /// Text was pasted.
    Done {
        words: u32,
    },
    /// Text could not be pasted; offer it for copying.
    Card {
        text: String,
        message: String,
    },
    Notice {
        message: String,
        error: bool,
        undo: bool,
    },
}

/// Everything the controller needs from the operating system.
pub trait Platform {
    fn start_capture(&mut self, microphone: &str) -> Result<()>;
    /// Stops recording and returns 16 kHz mono samples.
    fn stop_capture(&mut self) -> Vec<f32>;
    /// The 16 kHz mono samples recorded so far, from sample `from` on,
    /// without stopping. The samples are those `stop_capture` will return.
    fn recorded(&mut self, from: usize) -> Vec<f32>;
    fn target(&mut self) -> Target;
    fn focus(&mut self) -> Focus;
    /// The selected text in the focused app, for Command Mode.
    fn selection(&mut self) -> String;
    /// Types `text` into the focused app via the clipboard, restoring the
    /// previous clipboard after `restore_ms`.
    fn paste(&mut self, text: &str, keys: PasteKeys, restore_ms: u64) -> Result<()>;
    fn copy(&mut self, text: &str) -> Result<()>;
    fn press_enter(&mut self);
    fn chime(&mut self, chime: Chime);
    /// Mutes or restores system audio output.
    fn mute(&mut self, on: bool);
    fn show(&mut self, bar: Bar);
    fn save_audio(&mut self, name: &str, samples: &[f32]) -> Result<()>;
    fn load_audio(&self, name: &str) -> Result<Vec<f32>>;
    fn delete_audio(&mut self, name: &str);
    fn clock(&self) -> Clock;
    /// A monotonic clock in milliseconds.
    fn now_ms(&self) -> u64;
}

/// The loaded models. Loading is the shell's business; it may be slow.
pub trait Engines {
    /// The everyday recogniser and, if enabled and reachable, the rewriter.
    fn everyday(&mut self, settings: &Settings) -> Result<(&mut dyn Recognizer, Option<&dyn Rewriter>)>;
    /// The larger models for the nightly review.
    fn teacher(&mut self, settings: &Settings) -> Result<(&mut dyn Recognizer, Option<&dyn Rewriter>)>;
    /// Called when recording starts, to get models into memory early.
    fn warm(&mut self, settings: &Settings);
}

/// Whether two snapshots of the focused window belong to the same app. The
/// process is compared when both are known, otherwise the app name. A window
/// title can change while the user types, so it does not count.
fn same_app(now: &Target, then: &Target) -> bool {
    if !now.process.is_empty() && !then.process.is_empty() {
        now.process.eq_ignore_ascii_case(&then.process)
    } else {
        now.app.eq_ignore_ascii_case(&then.app)
    }
}

/// Whether a saved dictation's recogniser (a model file's name, or a
/// server's model) is the one these settings use.
fn same_recogniser(name: &str, speech: &speechify_core::settings::Speech) -> bool {
    if speech.remote_url.trim().is_empty() {
        name.starts_with(&speechify_core::catalog::dictation().id)
    } else {
        name == speech.remote_model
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
    /// The recording in progress, recognised and cleaned up as it is made.
    /// Declared first so that it is dropped first: work it left running
    /// elsewhere is told to stop before the engines are dropped.
    draft: Draft,
    platform: P,
    pub engines: E,
    pub(crate) store: Store,
    session: Session,
    target: Target,
    command: bool,
    /// The last cancelled or failed recording, for Undo and retry.
    kept: Option<(Vec<f32>, Target, bool, String)>,
    muted: bool,
    /// A recording started by a modifier-only shortcut, which may still be a
    /// quick tap until this time (`SETTLE_MS` after the press): its chime,
    /// mute and Listening bar are held back until then, and for good if it
    /// was a tap waiting for a second press.
    unsure: Option<(u64, Option<Bar>)>,
    /// How long the recogniser took over its last piece, which sets how
    /// long the next recording's pieces must be.
    piece_cost_ms: u64,
    /// The speech settings `piece_cost_ms` was measured with.
    cost_for: speechify_core::settings::Speech,
    rewrite_circuit: RewriteCircuit,
    rewrite_settings: speechify_core::settings::Rewrite,
}

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(crate) fn new(platform: P, engines: E, store: Store) -> Self {
        let rewrite_settings = store.settings().rewrite;
        // Until a piece has been timed, the last dictation says how slow the
        // recogniser is, so even the first recording cannot block for long.
        let speech = store.settings().speech;
        let piece_cost_ms = store
            .last()
            .filter(|last| same_recogniser(&last.speech_model, &speech))
            .map_or(0, |last| last.asr_ms as u64);
        Self {
            platform,
            engines,
            store,
            session: Session::new(),
            target: Target::default(),
            command: false,
            kept: None,
            muted: false,
            unsure: None,
            draft: Draft::default(),
            piece_cost_ms,
            cost_for: speech,
            rewrite_circuit: RewriteCircuit::default(),
            rewrite_settings,
        }
    }

    pub fn settings(&self) -> Settings {
        self.store.settings()
    }

    pub fn is_idle(&self) -> bool {
        !self.session.is_recording() && !self.session.is_busy()
    }

    /// Status consumers can explain why cleanup currently uses only rules.
    pub fn rewrite_retry_at_ms(&self) -> Option<u64> {
        self.rewrite_circuit
            .cooling(self.platform.now_ms())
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

    /// Feeds one input event through the state machine and carries out
    /// whatever it decides.
    pub fn handle(&mut self, event: Event) {
        self.handle_ago(event, 0);
    }

    pub fn handle_ago(&mut self, event: Event, ago_ms: u64) {
        let settings = self.store.settings();
        let unsure = matches!(event, Event::Down(bind) if bind.unsure(&settings.hotkeys));
        let mut started = false;
        let at = self.platform.now_ms().saturating_sub(ago_ms);
        for effect in self.session.handle(event, at) {
            match effect {
                Effect::Start => {
                    if !self.start(&settings, unsure, at) {
                        // The microphone did not open: skip the "listening" display.
                        break;
                    }
                    started = unsure;
                }
                Effect::Mode { command, locked } => {
                    self.command = command;
                    let bar = Bar::Listening { command, locked };
                    match &mut self.unsure {
                        // A double-tap lock is meant.
                        Some((_, held)) if !locked || started => *held = Some(bar),
                        _ => self.reveal(&settings, Some(bar)),
                    }
                }
                Effect::Stop { command } => {
                    let released = Instant::now();
                    self.reveal(&settings, None);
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
                    self.session.handle(Event::Finished, self.platform.now_ms());
                }
                Effect::Discard { keep } => {
                    self.unsure = None;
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
                    self.kept = keep.then(|| {
                        let selection = if self.command { self.platform.selection() } else { String::new() };
                        (audio, self.target.clone(), self.command, selection)
                    });
                    self.platform.show(Bar::Idle);
                }
                Effect::Retry => {
                    if let Some((audio, target, command, selection)) = self.kept.take() {
                        // A retry recognises it all again; what is known of the
                        // recogniser's speed carries on.
                        let draft = Draft::new(Live::costing(self.piece_cost_ms));
                        self.process(&settings, audio, draft, target, command, selection);
                    }
                    self.session.handle(Event::Finished, self.platform.now_ms());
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
        // A tap waiting for its second press stays quiet.
        if self.session.is_recording()
            && !self.session.awaits_tap()
            && self
                .unsure
                .as_ref()
                .is_some_and(|(until, _)| self.platform.now_ms() >= *until)
        {
            self.reveal(&settings, None);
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
        let pending = self.platform.recorded(self.draft.live.done());
        self.sync_rewrite_settings(settings);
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
        let now_ms = self.platform.now_ms();
        self.draft.clean(&into, (&mut self.rewrite_circuit, now_ms));
    }

    /// Gives the feedback a recording holds back while it may be typing,
    /// then shows `bar`, or the bar held back.
    fn reveal(&mut self, settings: &Settings, bar: Option<Bar>) {
        let mut bar = bar;
        if let Some((_, held)) = self.unsure.take() {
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

    fn start(&mut self, settings: &Settings, unsure: bool, at: u64) -> bool {
        // Remember where the text is headed before the bar or anything else can take focus.
        self.target = self.platform.target();
        // Another model or device has its own speed, still to be measured.
        if self.cost_for != settings.speech {
            self.piece_cost_ms = 0;
            self.cost_for = settings.speech.clone();
        }
        self.draft = Draft::new(Live::costing(self.piece_cost_ms));
        if let Err(error) = self.platform.start_capture(&settings.microphone) {
            self.session = Session::new();
            self.platform.chime(Chime::Error);
            self.notice(&error, true, false);
            return false;
        }
        self.unsure = Some((at + crate::hotkey::SETTLE_MS, None));
        if !unsure {
            self.reveal(settings, None);
        }
        self.sync_rewrite_settings(settings);
        let mut warm = settings.clone();
        warm.rewrite.enabled &= !self.rewrite_circuit.cooling(self.platform.now_ms()) || self.command;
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
        let now_ms = self.platform.now_ms();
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
        self.piece_cost_ms = draft.live.cost_ms();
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
                // A bare "press enter" typed nothing, so there is nothing to keep.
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
                // Keep the recording so nothing said is lost to a failure.
                self.kept = Some((audio, target, command, selection));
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

    /// Pastes into the focused field, or shows the copy card when there is
    /// nowhere to paste. Returns whether the text was pasted.
    fn deliver(&mut self, text: &str, target: &Target, press_enter: bool) -> bool {
        let category = categorize(target, &self.store.rules());
        let os = Os::current();
        let shown = text.trim_end().to_string();
        if !text.is_empty() {
            // The user may have moved to another app while this was being
            // recognised; typing there could replace whatever is selected.
            if !same_app(&self.platform.target(), target) {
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

    /// Saves the dictation and its recording. Returns whether it was stored.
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
            let name = format!("{}-{}.wav", clock.now, self.platform.now_ms() % 100_000);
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
        // A correction made in History is what the user wants to reuse.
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

    /// Applies the history setting now: deletes dictations past their time and
    /// their recordings. Dictating applies it too, but a change of setting or
    /// the passing of a day must not wait for the next dictation. Returns
    /// whether anything was removed, so the shell can refresh History.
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
        // A day with nothing to review should not load the large models.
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
