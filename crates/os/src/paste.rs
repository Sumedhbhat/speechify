use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use speechify_core::Result;
use std::time::Duration;

#[cfg(target_os = "macos")]
const PASTE_MODIFIER: Key = Key::Meta;
#[cfg(not(target_os = "macos"))]
const PASTE_MODIFIER: Key = Key::Control;
#[cfg(target_os = "macos")]
const MAC_V_KEY_CODE: u16 = 9;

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
        let pressed = self.press_paste();
        std::thread::sleep(SETTLE);
        self.restore(text, previous);
        pressed
    }

    fn press_paste(&mut self) -> Result<()> {
        self.keyboard.key(PASTE_MODIFIER, Direction::Press)?;
        let clicked = self.press_v();
        let released = self.keyboard.key(PASTE_MODIFIER, Direction::Release);
        clicked?;
        released?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn press_v(&mut self) -> enigo::InputResult<()> {
        self.keyboard.raw(MAC_V_KEY_CODE, Direction::Click)
    }

    #[cfg(not(target_os = "macos"))]
    fn press_v(&mut self) -> enigo::InputResult<()> {
        self.keyboard.key(Key::Unicode('v'), Direction::Click)
    }

    fn restore(&mut self, pasted: &str, previous: Option<String>) {
        let unchanged = self.clipboard.get_text().is_ok_and(|current| current == pasted);
        if let (true, Some(previous)) = (unchanged, previous) {
            let _ = self.clipboard.set_text(previous);
        }
    }
}
