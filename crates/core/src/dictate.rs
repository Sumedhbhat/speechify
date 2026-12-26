use crate::insight;
use crate::listen::{Job, Press, listen};
use crate::platform::Released;
use crate::{
    Chat, Cleaned, Entry, Event, Feedback, Kept, Library, Platform, Recognizer, Result, Rewriter, SAMPLE_RATE,
    Settings, TextPipeline,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use tracing::Span;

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
            library,
            platform,
            feedback,
            key_down,
            unpasted: VecDeque::new(),
        };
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
    library: &'a Library,
    platform: &'a mut P,
    feedback: &'a mut F,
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
        let model = recognizer.name().to_string();
        let mut dictation = recognizer.dictation()?;
        let mut audio = Vec::new();
        let mut length = 0;
        let (tail, released) = loop {
            let (samples, released) = press.hear()?;
            self.paste_unless_key_is_down();
            length += samples.len();
            if settings.keep_recordings {
                audio.extend_from_slice(&samples);
            }
            if let Some(released) = released {
                break (samples, released);
            }
            if let Some(text) = dictation.feed(&samples)? {
                self.feedback.report(Event::Heard(text));
            }
        };
        let Released::Spoken(released) = released else {
            self.feedback.report(Event::Cancelled);
            return Ok(());
        };
        let timed = released.enter();
        let heard = {
            let _timed = insight::finish_span().entered();
            dictation.feed(&tail)?;
            dictation.finish()?
        };
        if pipeline.polishes() {
            self.feedback.report(Event::Polishing);
        }
        let cleaned = pipeline.apply(&heard);
        let kept = Kept {
            text: &cleaned.text,
            raw: &heard,
            model: &model,
            ms: audio_millis(length),
        };
        let entry = self.remember(&kept, settings.keep_recordings);
        let text = self.report(cleaned);
        drop(timed);
        if text.is_empty() {
            return Ok(());
        }
        self.unpasted.push_back(Unpasted {
            text,
            dictation: press.span.clone(),
            released,
        });
        self.paste_unless_key_is_down();
        if let Some(entry) = entry.filter(|_| settings.keep_recordings)
            && let Err(error) = self.library.keep_recording(&entry, &audio)
        {
            self.fail_to_save(error.as_ref());
        }
        Ok(())
    }

    fn remember(&mut self, kept: &Kept<'_>, with_recording: bool) -> Option<Entry> {
        if kept.text.is_empty() {
            return None;
        }
        self.library
            .record(kept, with_recording)
            .map_err(|error| self.fail_to_save(error.as_ref()))
            .ok()
    }

    fn report(&mut self, cleaned: Cleaned) -> String {
        self.feedback.report(Event::Finished(cleaned.text.clone()));
        for problem in cleaned.problems {
            tracing::warn!(%problem, "pasted without polishing");
            self.feedback.report(Event::Unpolished(problem));
        }
        cleaned.text
    }

    fn fail_to_save(&mut self, error: &(dyn std::error::Error + Send + Sync)) {
        self.feedback
            .report(Event::Failed(format!("could not save the dictation: {error}")));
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

fn audio_millis(samples: usize) -> u64 {
    samples as u64 * 1000 / u64::from(SAMPLE_RATE)
}

fn polisher(settings: &Settings) -> Option<Box<dyn Rewriter>> {
    let chat = settings
        .polish
        .then(|| Chat::new(&settings.polish_url, &settings.polish_model))?;
    chat.warm_up();
    Some(Box::new(chat))
}
