use super::{Controller, Retry};
use crate::services::{Bar, Engines, Platform};
use speechify_core::audio::Chime;
use speechify_core::context::Target;
use speechify_core::pipeline::{self, Draft, Outcome, Request};
use speechify_core::settings::Settings;
use speechify_core::store;
use speechify_core::trace::Stage;

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn process(
        &mut self,
        settings: &Settings,
        audio: Vec<f32>,
        mut draft: Draft,
        target: Target,
        command: bool,
        selection: String,
    ) {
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
        let loading = draft.trace().child(Stage::Load).entered();
        let engines = self.engines.everyday(&active);
        drop(loading);
        let outcome = engines.and_then(|(recognizer, rewriter)| {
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
        self.last_piece_recognition_ms = draft.live.last_recognition_ms();
        let ending = match &outcome {
            Ok(Outcome::Silent) => Some((store::Ending::Silent, String::new())),
            Ok(Outcome::Nothing) => Some((store::Ending::Nothing, String::new())),
            Err(error) => Some((store::Ending::Failed, error.clone())),
            Ok(Outcome::Text { .. }) => None,
        };
        if let Some((ending, error)) = ending {
            self.note(settings, &draft, ending, error, audio.len());
        }
        match outcome {
            Ok(Outcome::Silent) => self.notice("No speech heard. Is your microphone muted?", true, false),
            Ok(Outcome::Nothing) => self.notice("Didn't catch that", false, false),
            Ok(Outcome::Text {
                paste,
                mut record,
                press_enter,
            }) => {
                let pasting = draft.trace().child(Stage::Paste).entered();
                let pasted = self.deliver(&paste, &target, press_enter);
                drop(pasting);
                record.trace = draft.trace().spans();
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
                self.retry_recording = Some(Retry {
                    audio,
                    target,
                    command,
                    selection,
                });
                self.session.offer_undo();
                self.notice(&error, true, true);
            }
        }
    }
}
