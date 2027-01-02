use crate::insight;
use crate::library::Take;
use crate::listen::{Job, Press, listen};
use crate::platform::Released;
use crate::transcription::{Ear, transcribe, transcribe_recording};
use crate::{
    Chat, Cleaned, Entry, Event, Feedback, Kept, Library, Platform, Recognizer, Result, Rewriter, SAMPLE_RATE,
    Settings, TextPipeline, Transcript,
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
    let left_over = library.unfinished();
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
        writer.recover(recognizer, left_over);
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
        let model = recognizer.name().to_string();
        let mut ear = Listening {
            writer: self,
            press,
            audio: Vec::new(),
            length: 0,
        };
        let outcome = transcribe(recognizer, &mut ear)?;
        let (audio, length) = (ear.audio, ear.length);
        let Some((heard, released)) = outcome else {
            if let Some(take) = &press.take {
                take.forget();
            }
            self.feedback.report(Event::Cancelled);
            return Ok(());
        };
        let timed = released.enter();
        let cleaned = self.clean(&pipeline, &heard);
        let kept = Kept {
            text: &cleaned.text,
            raw: &heard,
            model: &model,
            ms: audio_millis(length),
        };
        let entry = self.keep_in_history(&kept, settings.keep_recordings, press.take.as_ref());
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
        if let Some(entry) = entry.filter(|_| settings.keep_recordings) {
            self.keep_recording(&entry, &audio);
        }
        Ok(())
    }

    fn recover(&mut self, recognizer: &mut Recognizer, left_over: Vec<Take>) {
        for take in left_over {
            match self.library.has_recorded(&take) {
                Ok(true) => {
                    take.forget();
                    continue;
                }
                Ok(false) => {}
                Err(error) => {
                    self.fail_because(format!("could not read the history: {error}"));
                    continue;
                }
            }
            match take.read() {
                Ok(audio) => self.recover_take(recognizer, &take, audio),
                Err(error) => self.fail_because(format!("could not write down an unfinished recording: {error}")),
            }
        }
    }

    fn recover_take(&mut self, recognizer: &mut Recognizer, take: &Take, audio: Vec<f32>) {
        let settings = self.library.settings();
        let length = audio.len();
        let kept_audio = if settings.keep_recordings { audio.clone() } else { Vec::new() };
        let heard = match transcribe_recording(recognizer, audio) {
            Ok(heard) => heard,
            Err(error) => {
                self.fail_because(format!("could not write down an unfinished recording: {error}"));
                return;
            }
        };
        let pipeline = TextPipeline::for_dictation(settings.cleanup, &self.library.words(&settings), None);
        let text = if heard.is_empty() {
            String::new()
        } else {
            let cleaned = self.clean(&pipeline, &heard);
            self.report(cleaned)
        };
        let model = recognizer.name().to_string();
        let kept = Kept {
            text: &text,
            raw: &heard,
            model: &model,
            ms: audio_millis(length),
        };
        if let Some(entry) = self.keep_in_history(&kept, settings.keep_recordings, Some(take))
            && settings.keep_recordings
        {
            self.keep_recording(&entry, &kept_audio);
        }
    }

    fn keep_in_history(&mut self, kept: &Kept<'_>, with_recording: bool, take: Option<&Take>) -> Option<Entry> {
        let saved = match (kept.text.is_empty(), take) {
            (true, _) => Ok(None),
            (false, Some(take)) => self.library.record_from(kept, with_recording, take).map(Some),
            (false, None) => self.library.record(kept, with_recording).map(Some),
        };
        match saved {
            Ok(entry) => {
                if let Some(take) = take {
                    take.forget();
                }
                entry
            }
            Err(error) => {
                self.fail_because(format!("could not save the dictation: {error}"));
                None
            }
        }
    }

    fn keep_recording(&mut self, entry: &Entry, audio: &[f32]) {
        if let Err(error) = self.library.keep_recording(entry, audio) {
            self.fail_because(format!("could not save the dictation: {error}"));
        }
    }

    fn clean(&mut self, pipeline: &TextPipeline, heard: &str) -> Cleaned {
        if pipeline.polishes() {
            self.feedback.report(Event::Polishing);
        }
        pipeline.apply(heard)
    }

    fn report(&mut self, cleaned: Cleaned) -> String {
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

    fn fail_because(&mut self, reason: String) {
        let error: crate::Error = reason.into();
        self.fail(error.as_ref());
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

struct Listening<'w, 'a, 'p, P, F, R> {
    writer: &'w mut Writer<'a, P, F>,
    press: &'p Press<R>,
    audio: Vec<f32>,
    length: usize,
}

impl<P: Platform, F: Feedback, R> Ear for Listening<'_, '_, '_, P, F, R> {
    fn hear(&mut self) -> Result<(Vec<f32>, Option<Released>)> {
        let (samples, released) = self.press.hear()?;
        self.writer.paste_unless_key_is_down();
        self.length += samples.len();
        if self.press.settings.keep_recordings {
            self.audio.extend_from_slice(&samples);
        }
        Ok((samples, released))
    }

    fn heard(&mut self, live: Transcript) {
        self.writer.feedback.report(Event::Heard(live));
    }
}
