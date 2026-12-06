use crate::dictation::session::{Effect, Event, Session};
use crate::services::{Bar, Engines, Platform};
use speechify_core::context::Target;
use speechify_core::pipeline::Draft;
use speechify_core::services::RewriteCircuit;
use speechify_core::settings::Settings;
use speechify_core::store::Store;

mod copy_last;
mod deliver;
mod discard;
mod feedback;
mod listen;
mod mode;
mod notice;
mod paste_last;
mod process;
mod remember;
mod retry;
mod review;
mod start;
mod stop;

#[cfg(feature = "fakes")]
pub use deliver::{app_name, targets_share_application};

#[cfg_attr(feature = "fakes", visibility::make(pub))]
fn matches_configured_speech_model(recorded_model: &str, speech_settings: &speechify_core::settings::Speech) -> bool {
    if speech_settings.remote_url.trim().is_empty() {
        let local_model = speechify_core::catalog::dictation();
        recorded_model.starts_with(&local_model.id)
    } else {
        recorded_model == speech_settings.remote_model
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
}

impl<P: Platform, E: Engines> Controller<P, E> {
    #[cfg_attr(feature = "fakes", visibility::make(pub))]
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
                Effect::Mode { command, locked } => self.mode(&settings, command, locked, started),
                Effect::Stop { command } => self.stop(&settings, command),
                Effect::Discard { keep } => self.discard(&settings, keep),
                Effect::Retry => self.retry(&settings),
                Effect::PasteLast => self.paste_last(),
                Effect::CopyLast => self.copy_last(),
                Effect::Notice(notice) => self.notify(notice),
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
}

#[cfg(feature = "fakes")]
impl<P: Platform, E: Engines> Controller<P, E> {
    pub fn platform(&self) -> &P {
        &self.platform
    }
    pub fn platform_mut(&mut self) -> &mut P {
        &mut self.platform
    }
    pub fn store(&self) -> &Store {
        &self.store
    }
    pub fn store_mut(&mut self) -> &mut Store {
        &mut self.store
    }
    pub fn draft(&self) -> &Draft {
        &self.draft
    }
    pub fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }
    pub fn last_piece_recognition_ms(&self) -> u64 {
        self.last_piece_recognition_ms
    }
    pub fn last_piece_recognition_ms_mut(&mut self) -> &mut u64 {
        &mut self.last_piece_recognition_ms
    }
}
