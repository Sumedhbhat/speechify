use speechify_core::Event;
use std::io::Write;

const WIDTH: usize = 100;

pub fn show(event: Event) {
    match event {
        Event::Ready => eprintln!("Ready. Hold Right Shift and speak."),
        Event::Heard(text) => {
            let line = format!("{}\x1b[2m{}\x1b[0m", text.committed, text.tentative);
            let start = line.char_indices().rev().nth(WIDTH).map_or(0, |(index, _)| index);
            eprint!("\r\x1b[2K{}", &line[start..]);
            let _ = std::io::stderr().flush();
        }
        Event::Finished(text) => eprintln!("\r\x1b[2K{text}"),
        Event::Failed(error) => eprintln!("\r\x1b[2Kspeechify: {error}"),
    }
}
