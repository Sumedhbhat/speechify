use speechify_core::{Event, Feedback, Transcript};
use std::io::Write;

const WIDTH: usize = 100;
const DIM: &str = "\x1b[2m";
const RESET: &str = "\x1b[0m";
const CLEAR_LINE: &str = "\r\x1b[2K";

pub struct Terminal;

impl Feedback for Terminal {
    fn report(&mut self, event: Event) {
        match event {
            Event::Ready => eprintln!("Ready. Hold Right Shift and speak."),
            Event::Heard(text) => show_live(&text),
            Event::Finished(text) => eprintln!("{CLEAR_LINE}{text}"),
            Event::Cancelled => eprint!("{CLEAR_LINE}"),
            Event::Failed(error) => eprintln!("{CLEAR_LINE}speechify: {error}"),
        }
    }
}

fn show_live(text: &Transcript) {
    let tentative = last_chars(&text.tentative, WIDTH);
    let committed = last_chars(&text.committed, WIDTH - tentative.chars().count());
    eprint!("{CLEAR_LINE}{committed}{DIM}{tentative}{RESET}");
    let _ = std::io::stderr().flush();
}

fn last_chars(text: &str, count: usize) -> &str {
    let skip = text.chars().count().saturating_sub(count);
    text.char_indices().nth(skip).map_or("", |(index, _)| &text[index..])
}
