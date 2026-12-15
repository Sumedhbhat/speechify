use crate::{Dictation, Event, Feedback, Library, Platform, Recognizer, Recording, Result, TextPipeline};
use std::thread::sleep;
use std::time::{Duration, Instant};

const SHORTEST_PRESS: Duration = Duration::from_millis(300);
const POLL: Duration = Duration::from_millis(15);

pub fn run(
    recognizer: &mut Recognizer,
    library: &Library,
    platform: &mut impl Platform,
    feedback: &mut impl Feedback,
) -> ! {
    feedback.report(Event::Ready);
    loop {
        wait_for_press(platform);
        let cleanup = TextPipeline::for_settings(&library.settings());
        if let Err(error) = dictate(recognizer, &cleanup, platform, feedback) {
            feedback.report(Event::Failed(error.to_string()));
        }
    }
}

fn wait_for_press(platform: &impl Platform) {
    while platform.key_held() {
        sleep(POLL);
    }
    while !platform.key_held() {
        sleep(POLL);
    }
}

pub fn dictate(
    recognizer: &mut Recognizer,
    cleanup: &TextPipeline,
    platform: &mut impl Platform,
    feedback: &mut impl Feedback,
) -> Result<()> {
    let pressed = Instant::now();
    let mut recording = platform.record()?;
    let mut dictation = recognizer.dictation()?;
    stream_while_held(platform, &mut recording, &mut dictation, feedback)?;
    let held = pressed.elapsed();
    let tail = recording.stop()?;
    if held < SHORTEST_PRESS {
        feedback.report(Event::Cancelled);
        return Ok(());
    }
    dictation.feed(&tail)?;
    let text = cleanup.apply(&dictation.finish()?);
    feedback.report(Event::Finished(text.clone()));
    if !text.is_empty() {
        platform.paste(&text)?;
    }
    Ok(())
}

fn stream_while_held<P: Platform>(
    platform: &P,
    recording: &mut P::Recording,
    dictation: &mut Dictation<'_>,
    feedback: &mut impl Feedback,
) -> Result<()> {
    while platform.key_held() {
        if let Some(text) = dictation.feed(&recording.take()?)? {
            feedback.report(Event::Heard(text));
        }
        sleep(POLL);
    }
    Ok(())
}
