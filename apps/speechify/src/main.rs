use speechify_core::{Recognizer, Result};
use speechify_os::{Desktop, Terminal};

fn main() {
    if let Err(error) = start() {
        eprintln!("speechify: {error}");
        std::process::exit(1);
    }
}

fn start() -> Result<()> {
    let path = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("SPEECHIFY_MODEL").ok())
        .ok_or("usage: speechify <streaming-model.gguf>, or set SPEECHIFY_MODEL")?;
    let mut recognizer = Recognizer::load(&path)?;
    let mut desktop = Desktop::new()?;
    speechify_core::run(&mut recognizer, &mut desktop, &mut Terminal)?;
    Err("the keyboard can no longer be heard".into())
}
