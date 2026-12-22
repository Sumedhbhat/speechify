use handy_keys::{KeyboardListener, Modifiers};
use speechify_core::{KeyEvent, Result};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

const PASTED: handy_keys::Key = handy_keys::Key::V;

pub fn listen() -> Result<Receiver<KeyEvent>> {
    let listener = KeyboardListener::new().map_err(refused)?;
    let (sender, keys) = channel();
    std::thread::spawn(move || {
        let mut held = false;
        while let Ok(event) = listener.recv() {
            let at = Instant::now();
            let down = match event.changed_modifier {
                Some(Modifiers::SHIFT_RIGHT) => event.is_key_down,
                None if held && event.key != Some(PASTED) && !event.modifiers.contains(Modifiers::SHIFT_RIGHT) => false,
                _ => continue,
            };
            held = down;
            if sender.send(KeyEvent { down, at }).is_err() {
                return;
            }
        }
    });
    Ok(keys)
}

fn refused(error: handy_keys::Error) -> String {
    match error {
        handy_keys::Error::AccessibilityNotGranted => "Speechify needs permission to hear its key. Allow it in \
             System Settings > Privacy & Security > Accessibility, then quit Speechify and start it again."
            .into(),
        other => format!("cannot read the keyboard: {other}"),
    }
}
