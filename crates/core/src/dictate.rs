use crate::insight;
use crate::library::{Recording, read_recording};
use crate::listen::{Job, Press, listen};
use crate::platform::Released;
use crate::transcription::{Ear, transcribe, transcribe_recording};
use crate::{
    Chat, Event, Feedback, Library, Platform, Recognizer, Result, Rewriter, SAMPLE_RATE, Settings, TextPipeline,
    Transcript,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use tracing::Span;

const LONGEST: usize = 20 * 60 * SAMPLE_RATE as usize;

pub fn run(
    recognizer: &mut Recognizer,
    library: &Library,
    platform: &mut impl Platform,
    feedback: &mut impl Feedback,
) -> Result<()> {
    let keys = platform.keys()?;
    let microphone = platform.microphone();
    let key_down = &AtomicBool::new(false);
    let (sender, jobs) = channel();
    let tracing = tracing::dispatcher::get_default(Clone::clone);
    feedback.report(Event::Ready);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            tracing::dispatcher::with_default(&tracing, || {
                listen(&keys, &microphone, library, key_down, &sender);
            });
        });
        let mut writer = Writer {
            platform,
            feedback,
            library,
            key_down,
            unpasted: VecDeque::new(),
        };
        writer.recover(recognizer);
        for job in jobs {
            match job {
                Job::Dictate(press) => writer.dictate(recognizer, &press),
                Job::KeyUp => writer.paste_unless_key_is_down(),
            }
        }
    });
    Ok(())
}

struct Writer<'a, P, F> {
    platform: &'a mut P,
    feedback: &'a mut F,
    library: &'a Library,
    key_down: &'a AtomicBool,
    unpasted: VecDeque<Unpasted>,
}

struct Unpasted {
    text: String,
    dictation: Span,
    released: Span,
}

impl<P: Platform, F: Feedback> Writer<'_, P, F> {
    fn dictate<R>(&mut self, recognizer: &mut Recognizer, press: &Press<R>) {
        let _timed = press.span.enter();
        if let Err(error) = self.write_down(recognizer, press) {
            press.close_microphone();
            self.fail(error.as_ref());
        }
    }

    fn write_down<R>(&mut self, recognizer: &mut Recognizer, press: &Press<R>) -> Result<()> {
        let settings = &press.settings;
        let pipeline = TextPipeline::for_dictation(settings.cleanup, &press.vocabulary, polisher(settings));
        let recording = self
            .library
            .start_recording()
            .map_err(|error| tracing::warn!(%error, "the recording is not kept while you speak"))
            .ok();
        let mut ear = Listening {
            writer: self,
            press,
            recording,
            heard: 0,
        };
        let Some((heard, released)) = transcribe(recognizer, &mut ear)? else {
            ear.discard_recording();
            self.feedback.report(Event::Cancelled);
            return Ok(());
        };
        let recording = ear.recording.take();
        let timed = released.enter();
        let text = self.clean(&pipeline, &heard);
        drop(timed);
        if let Some(recording) = recording {
            recording.discard();
        }
        if !text.is_empty() {
            self.unpasted.push_back(Unpasted {
                text,
                dictation: press.span.clone(),
                released,
            });
            self.paste_unless_key_is_down();
        }
        Ok(())
    }

    fn recover(&mut self, recognizer: &mut Recognizer) {
        for path in self.library.unfinished() {
            let settings = self.library.settings();
            let pipeline = TextPipeline::for_dictation(settings.cleanup, &self.library.vocabulary(), None);
            let heard = read_recording(&path).and_then(|audio| transcribe_recording(recognizer, audio));
            match heard {
                Ok(heard) => {
                    if !heard.is_empty() {
                        self.clean(&pipeline, &heard);
                    }
                    let _ = std::fs::remove_file(&path);
                }
                Err(error) => {
                    let error: crate::Error = format!("could not write down an unfinished recording: {error}").into();
                    self.fail(error.as_ref());
                }
            }
        }
    }

    fn clean(&mut self, pipeline: &TextPipeline, heard: &str) -> String {
        if pipeline.polishes() {
            self.feedback.report(Event::Polishing);
        }
        let cleaned = pipeline.apply(heard);
        self.feedback.report(Event::Finished(cleaned.text.clone()));
        for problem in cleaned.problems {
            tracing::warn!(%problem, "pasted without polishing");
            self.feedback.report(Event::Unpolished(problem));
        }
        cleaned.text
    }

    fn paste_unless_key_is_down(&mut self) {
        while !self.key_down.load(Ordering::SeqCst) {
            let Some(next) = self.unpasted.pop_front() else { return };
            let _dictation = next.dictation.enter();
            let _released = next.released.enter();
            let _timed = insight::paste_span().entered();
            match self.platform.paste(&next.text) {
                Ok(()) => insight::pasted(),
                Err(error) => self.fail(error.as_ref()),
            }
        }
    }

    fn fail(&mut self, error: &(dyn std::error::Error + Send + Sync)) {
        tracing::error!(%error, "dictation failed");
        self.feedback.report(Event::Failed(error.to_string()));
    }
}

fn polisher(settings: &Settings) -> Option<Box<dyn Rewriter>> {
    let chat = settings
        .polish
        .then(|| Chat::new(&settings.polish_url, &settings.polish_model))?;
    chat.warm_up();
    Some(Box::new(chat))
}

struct Listening<'w, 'a, 'p, P, F, R> {
    writer: &'w mut Writer<'a, P, F>,
    press: &'p Press<R>,
    recording: Option<Recording>,
    heard: usize,
}

impl<P, F, R> Listening<'_, '_, '_, P, F, R> {
    fn discard_recording(&mut self) {
        if let Some(recording) = self.recording.take() {
            recording.discard();
        }
    }
}

impl<P: Platform, F: Feedback, R> Ear for Listening<'_, '_, '_, P, F, R> {
    fn hear(&mut self) -> Result<(Vec<f32>, Option<Released>)> {
        let (mut samples, mut released) = self.press.hear()?;
        let room = LONGEST.saturating_sub(self.heard);
        samples.truncate(room);
        if released.is_none() && samples.len() == room {
            tracing::warn!("the recording reached 20 minutes and was stopped");
            self.press.close_microphone();
            released = Some(Released::Spoken(insight::released_span(&self.press.span)));
        }
        if let Some(recording) = &mut self.recording
            && let Err(error) = recording.append(&samples)
        {
            tracing::warn!(%error, "the recording is no longer kept while you speak");
            self.recording = None;
        }
        self.heard += samples.len();
        self.writer.paste_unless_key_is_down();
        Ok((samples, released))
    }

    fn heard(&mut self, live: Transcript) {
        self.writer.feedback.report(Event::Heard(live));
    }
}
