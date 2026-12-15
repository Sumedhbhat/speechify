use crate::insight;
use crate::shortcut::{Trigger, pressed_within};
use crate::{
    Chat, Dictation, Event, Feedback, Library, Platform, Recognizer, Recording, Result, Rewriter, Settings,
    TextPipeline,
};
use std::thread::sleep;
use std::time::{Duration, Instant};

const SHORTEST_PRESS: Duration = Duration::from_millis(300);
const DOUBLE_TAP: Duration = Duration::from_millis(400);
const POLL: Duration = Duration::from_millis(15);

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Cancelled,
    Delivered,
}

pub fn run(recognizer: &mut Recognizer, library: &Library, platform: &mut impl Platform, feedback: &mut impl Feedback) {
    feedback.report(Event::Ready);
    while wait_for_press(platform, library) {
        let settings = library.settings();
        let pipeline = TextPipeline::for_dictation(settings.cleanup, &library.vocabulary(), polisher(&settings));
        let first = dictate(recognizer, &pipeline, platform, feedback, Trigger::Hold(settings.key));
        let tapped = matches!(first, Ok(Outcome::Cancelled));
        let result = if tapped && settings.hands_free && pressed_within(platform, settings.key, DOUBLE_TAP, POLL) {
            dictate(
                recognizer,
                &pipeline,
                platform,
                feedback,
                Trigger::until_next_tap(settings.key),
            )
        } else {
            first
        };
        if let Err(error) = result {
            tracing::error!(%error, "dictation failed");
            feedback.report(Event::Failed(error.to_string()));
        }
    }
}

fn polisher(settings: &Settings) -> Option<Box<dyn Rewriter>> {
    let chat = settings
        .polish
        .then(|| Chat::new(&settings.polish_url, &settings.polish_model))?;
    chat.warm_up();
    Some(Box::new(chat))
}

fn wait_for_press(platform: &impl Platform, library: &Library) -> bool {
    let key = || library.settings().key;
    while platform.running() && platform.key_held(key()) {
        sleep(POLL);
    }
    while platform.running() && !platform.key_held(key()) {
        sleep(POLL);
    }
    platform.running()
}

pub fn dictate(
    recognizer: &mut Recognizer,
    pipeline: &TextPipeline,
    platform: &mut impl Platform,
    feedback: &mut impl Feedback,
    mut trigger: Trigger,
) -> Result<Outcome> {
    let _timed = insight::dictation_span().entered();
    let pressed = Instant::now();
    let mut recording = platform.record()?;
    let mut dictation = recognizer.dictation()?;
    let released_at_once = !trigger.still_on(platform);
    if !released_at_once {
        stream_while_on(platform, &mut trigger, &mut recording, &mut dictation, feedback)?;
    }
    let held = pressed.elapsed();
    let _released = insight::released_span().entered();
    let tail = recording.stop()?;
    let tapped = released_at_once || held < SHORTEST_PRESS;
    if trigger.cancels_short_presses() && tapped {
        feedback.report(Event::Cancelled);
        return Ok(Outcome::Cancelled);
    }
    let heard = {
        let _timed = insight::finish_span().entered();
        dictation.feed(&tail)?;
        dictation.finish()?
    };
    if pipeline.polishes() {
        feedback.report(Event::Polishing);
    }
    let cleaned = pipeline.apply(&heard);
    feedback.report(Event::Finished(cleaned.text.clone()));
    for problem in cleaned.problems {
        tracing::warn!(%problem, "pasted without polishing");
        feedback.report(Event::Unpolished(problem));
    }
    if !cleaned.text.is_empty() {
        let _timed = insight::paste_span().entered();
        platform.paste(&cleaned.text)?;
        insight::pasted();
    }
    Ok(Outcome::Delivered)
}

fn stream_while_on<P: Platform>(
    platform: &P,
    trigger: &mut Trigger,
    recording: &mut P::Recording,
    dictation: &mut Dictation<'_>,
    feedback: &mut impl Feedback,
) -> Result<()> {
    while trigger.still_on(platform) {
        if let Some(text) = dictation.feed(&recording.take()?)? {
            feedback.report(Event::Heard(text));
        }
        sleep(POLL);
    }
    Ok(())
}
