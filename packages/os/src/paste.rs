use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use speechify_core::Result;
use std::time::Duration;

#[cfg(target_os = "macos")]
const PASTE_MODIFIER: Key = Key::Meta;
#[cfg(not(target_os = "macos"))]
const PASTE_MODIFIER: Key = Key::Control;

const SETTLE: Duration = Duration::from_millis(150);

pub struct Paster {
    clipboard: Clipboard,
    keyboard: Enigo,
}

impl Paster {
    pub fn new() -> Result<Paster> {
        Ok(Paster {
            clipboard: Clipboard::new()?,
            keyboard: Enigo::new(&Settings::default())?,
        })
    }

    pub fn paste(&mut self, text: &str) -> Result<()> {
        let previous = self.clipboard.get_text().ok();
        self.clipboard.set_text(text)?;
        self.keyboard.key(PASTE_MODIFIER, Direction::Press)?;
        self.keyboard.key(Key::Unicode('v'), Direction::Click)?;
        self.keyboard.key(PASTE_MODIFIER, Direction::Release)?;
        std::thread::sleep(SETTLE);
        if let Some(previous) = previous {
            self.clipboard.set_text(previous)?;
        }
        Ok(())
    }
}
