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
use speechify_core::settings::{Retention, Settings, Unload};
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
    fn preload(&mut self, settings: &Settings);
    fn release(&mut self) -> bool;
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
    used_ms: Option<u64>,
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
            used_ms: None,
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
        self.used_ms = Some(self.platform.now_ms());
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
        self.used_ms = Some(self.platform.now_ms());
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

    pub fn preload(&mut self) {
        let settings = self.store.settings();
        if settings.speech.unload != Unload::Immediately {
            self.engines.preload(&settings);
            self.used_ms = Some(self.platform.now_ms());
        }
    }

    pub fn reload(&mut self) {
        if self.used_ms.is_some() {
            self.engines.preload(&self.store.settings());
            self.used_ms = Some(self.platform.now_ms());
        }
    }

    pub fn release_if_unused(&mut self) -> bool {
        let Some(used) = self.used_ms else { return false };
        let Some(keep) = self.store.settings().speech.unload.after_ms() else { return false };
        if !self.is_idle() || self.platform.now_ms().saturating_sub(used) < keep || !self.engines.release() {
            return false;
        }
        self.used_ms = None;
        true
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
mod tests {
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
        /// The app focused from now on, if the user switched.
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
            // As if the whole recording had already been made.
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
        fn now_ms(&self) -> u64 {
            self.now
        }
    }

    struct Models {
        asr: Fixed,
        llm: Option<Scripted>,
        /// Used instead of `asr` and `llm` when set: they work on threads of their own.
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
    fn speech_is_recognised_while_the_user_is_still_talking() {
        let mut app = app(&["first part", "and the second part"]);
        app.engines.asr.detects = true;
        app.platform.audio = [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat();
        app.handle(Event::Down(Bind::PushToTalk));
        app.platform.now += 5000;
        // A tick while recording recognises the speech before the pause.
        app.handle(Event::Tick);
        assert_eq!(app.engines.asr.heard.len(), 1);
        assert_eq!(app.engines.asr.heard[0].0, 4000 * 16 + 4800);
        app.platform.now += 2000;
        app.handle(Event::Up(Bind::PushToTalk));
        // Only the words after the pause were left to recognise.
        assert_eq!(app.engines.asr.heard.len(), 2);
        assert_eq!(app.engines.asr.heard[1].3, "first part");
        assert_eq!(
            app.platform.log.last().unwrap(),
            "paste:First part and the second part. |Standard|usual delay"
        );
        // The saved recording is the whole of it.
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
        // The first block was cleaned up during the recording.
        assert_eq!(app.engines.llm.as_ref().unwrap().seen.borrow().len(), 1);
        app.platform.now += 2000;
        app.handle(Event::Up(Bind::PushToTalk));
        assert_eq!(
            app.platform.log.last().unwrap(),
            "paste:The plan is simple. That is all for this week. |Standard|usual delay"
        );
        // Command Mode recognises early but never cleans up early.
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

        // A piece is being recognised when the user cancels: the cancel
        // does not wait for it.
        let held = gate.lock().unwrap();
        app.handle(Event::Down(Bind::PushToTalk));
        app.platform.now += 5000;
        app.handle(Event::Tick);
        app.handle(Event::Down(Bind::Cancel));
        app.handle(Event::Released);
        assert!(
            matches!(app.platform.bars.last(), Some(Bar::Notice { message, .. }) if message == "Dictation cancelled")
        );
        drop(held);

        // A block is with the model when the user lets go: the release
        // waits for it and uses it.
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
        assert_eq!(fresh.piece_cost_ms, 30_000);
        assert_eq!(std::mem::take(&mut app.piece_cost_ms), 0);
        // Only a dictation made with the model now in use says anything.
        let mut speech = speechify_core::settings::Settings::default().speech;
        assert!(same_recogniser("parakeet-unified-en-0.6b-Q8_0", &speech));
        // Dictations from models older versions offered say nothing.
        assert!(!same_recogniser("whisper-large-v3-turbo-Q8_0", &speech));
        assert!(!same_recogniser("anything", &speech));
        speech.remote_url = "http://server".into();
        assert!(same_recogniser("whisper-large-v3-turbo", &speech));
        assert!(!same_recogniser("whisper-large-v3-turbo-Q8_0", &speech));
    }

    #[test]
    fn a_slow_recogniser_makes_the_next_recordings_pieces_longer() {
        let mut app = app(&["slow", "next"]);
        app.engines.asr.detects = true;
        dictate(&mut app);
        // Pretend the end of that dictation took 30 s to recognise.
        app.piece_cost_ms = app.piece_cost_ms.max(30_000);
        app.platform.audio = [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat();
        app.handle(Event::Down(Bind::PushToTalk));
        app.platform.now += 5000;
        app.handle(Event::Tick);
        // A 5 s piece would take longer than it lasts: nothing is recognised early.
        assert_eq!(app.engines.asr.heard.len(), 1);
        app.platform.now += 2000;
        app.handle(Event::Up(Bind::PushToTalk));
        assert_eq!(app.engines.asr.heard.len(), 2);
        // The last recognition's time is what the next recording goes by,
        // so a faster recogniser brings it down again.
        assert!(app.piece_cost_ms < 30_000);
        // A different device starts unmeasured.
        app.piece_cost_ms = 30_000;
        set(&mut app, |s| s.speech.device = "cpu".into());
        app.engines.asr.answers = vec![Ok("faster".into())];
        app.handle(Event::Down(Bind::PushToTalk));
        assert_eq!(app.piece_cost_ms, 0);
    }

    #[test]
    fn listening_early_never_gets_in_the_way() {
        let mut app = app(&["cancelled words", "all of it"]);
        app.engines.asr.detects = true;
        app.platform.audio = [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat();
        // A model that will not load is simply not used until the end.
        app.engines.broken = Some("loading".into());
        app.handle(Event::Down(Bind::PushToTalk));
        app.platform.now += 5000;
        app.handle(Event::Tick);
        assert!(app.engines.asr.heard.is_empty());
        app.engines.broken = None;
        app.handle(Event::Tick);
        assert_eq!(app.engines.asr.heard.len(), 1);
        // A cancelled recording's pieces are forgotten with it.
        app.handle(Event::Down(Bind::Cancel));
        app.handle(Event::Released);
        app.platform.audio = tone(3000, 0.3);
        app.handle(Event::Down(Bind::PushToTalk));
        app.platform.now += 3000;
        app.handle(Event::Up(Bind::PushToTalk));
        assert_eq!(app.engines.asr.heard.len(), 2);
        assert_eq!(app.engines.asr.heard[1].3, "");
        assert_eq!(app.store.last().unwrap().raw, "all of it");
        // Ticks while idle do not listen.
        app.handle(Event::Tick);
        assert_eq!(app.engines.asr.heard.len(), 2);
        // Without a voice detector, listening stops after the first look.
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
        // Right Shift held alone until it settled: it is dictation at once.
        app.platform.now += 1000;
        app.handle_ago(Event::Down(Bind::PushToTalk), crate::hotkey::SETTLE_MS);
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
        // Let go before it settled: still quiet, as it may be a tap.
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
        app.handle_ago(Event::Up(Bind::PushToTalk), 600);
        assert_eq!(app.platform.log, vec!["start:"]);
        app.handle_ago(Event::Down(Bind::PushToTalk), 450);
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

        // Later, with a field focused, "paste last" delivers it.
        app.platform.focus = Some(Focus::Unknown);
        app.handle(Event::Down(Bind::PasteLast));
        app.handle(Event::Released);
        assert_eq!(
            app.platform.log.last().unwrap(),
            "paste:Note to self buy milk.|Standard|usual delay"
        );
        assert_eq!(app.store.last().unwrap().outcome, store::Outcome::Pasted);

        // A paste that fails also falls back to the card.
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
        // Paste-last types into whatever is focused now: that is the point of it.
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
        assert!(same_app(&target("Slack", "Slack.EXE"), &target("Slack", "slack.exe")));
        assert!(!same_app(&target("Slack", "slack.exe"), &target("Slack", "teams.exe")));
        assert!(same_app(&target("Notes", ""), &target("notes", "notes.app")));
        assert!(!same_app(&target("Notes", ""), &target("Mail", "")));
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
        // Nothing left to remove: nothing to report.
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
        // A stray tap keeps nothing, so Undo afterwards does nothing.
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

        // The speech engine failing keeps the audio for a retry.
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

        // A microphone that will not open resets the session.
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

        // "Press enter" on its own presses Enter and pastes nothing.
        app.engines.asr = Fixed::new(&["press enter", "quiet one"]);
        dictate(&mut app);
        assert_eq!(app.platform.log.last().unwrap(), "enter");
        assert!(!app.platform.log[6..].iter().any(|entry| entry.starts_with("paste")));

        // "Never store" keeps no history at all.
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
        // 1.8e9 s is 03:50 in India: past the 2 am default.
        app.engines.teacher_asr = Fixed::new(&["Ask Sumedh about the launch plan.", "Tell Sumedh it shipped on time."]);
        let report = app.review_if_due(false, &|| true).unwrap().unwrap();
        assert_eq!(report.reviewed, 2);
        assert_eq!(report.learned.len(), 1);
        assert_eq!(app.store.dictionary().unwrap()[0].term, "Sumedh");
        assert!(app.store.get("teacher_last_report").unwrap().contains("\"reviewed\":2"));
        // Not due again today, unless forced; then there is nothing left to review.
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
        app.piece_cost_ms = 5000;
        app.handle(Event::BarCancel);
        app.handle(Event::Undo);
        assert!(app.engines.asr.heard.is_empty());
        assert_eq!(app.piece_cost_ms, 5000);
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
}
