use handy_keys::{KeyboardListener, Modifiers};
use speechify_core::{Key, KeyEvent, Result};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

const KEYS: [(Modifiers, Key); 3] = [
    (Modifiers::SHIFT_RIGHT, Key::RightShift),
    (Modifiers::OPT_RIGHT, Key::RightAlt),
    (Modifiers::CTRL_RIGHT, Key::RightControl),
];
const PASTED: handy_keys::Key = handy_keys::Key::V;

pub fn listen() -> Result<Receiver<KeyEvent>> {
    let listener = KeyboardListener::new().map_err(refused)?;
    let (sender, keys) = channel();
    std::thread::spawn(move || {
        let mut held = Modifiers::empty();
        while let Ok(event) = listener.recv() {
            let at = Instant::now();
            let changed = match event.changed_modifier {
                Some(modifier) => modifier,
                None if event.key == Some(PASTED) => continue,
                None => held - event.modifiers,
            };
            for (modifier, key) in KEYS {
                if !changed.contains(modifier) {
                    continue;
                }
                let down = event.is_key_down && event.changed_modifier.is_some();
                held.set(modifier, down);
                if sender.send(KeyEvent { key, down, at }).is_err() {
                    return;
                }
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
