use crate::insight;
use crate::listen::{Job, Press, listen};
use crate::platform::Released;
use crate::{Chat, Event, Feedback, Library, Platform, Recognizer, Result, Rewriter, Settings, TextPipeline};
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
        let mut dictation = recognizer.dictation()?;
        let (tail, released) = loop {
            let (samples, released) = press.hear()?;
            self.paste_unless_key_is_down();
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
        let text = self.clean(&pipeline, &heard);
        drop(timed);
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
