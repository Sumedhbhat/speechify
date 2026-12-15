use crate::{Event, Platform, Recognizer, Recording, Result};
use std::thread::sleep;
use std::time::{Duration, Instant};

const SHORTEST_PRESS: Duration = Duration::from_millis(300);
const POLL: Duration = Duration::from_millis(15);

pub fn run(recognizer: &mut Recognizer, platform: &mut impl Platform) -> ! {
    platform.report(Event::Ready);
    loop {
        wait_for_press(platform);
        if let Err(error) = dictate(recognizer, platform) {
            platform.report(Event::Failed(error.to_string()));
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

pub fn dictate(recognizer: &mut Recognizer, platform: &mut impl Platform) -> Result<()> {
    let pressed = Instant::now();
    let mut recording = platform.record()?;
    let mut dictation = recognizer.dictation()?;
    while platform.key_held() {
        if let Some(text) = dictation.feed(&recording.take())? {
            platform.report(Event::Heard(text));
        }
        sleep(POLL);
    }
    let tail = recording.stop();
    if pressed.elapsed() < SHORTEST_PRESS {
        return Ok(());
    }
    dictation.feed(&tail)?;
    let text = dictation.finish()?;
    platform.report(Event::Finished(text.clone()));
    if !text.is_empty() {
        platform.paste(&text)?;
    }
    Ok(())
}
