use arboard::{Clipboard, SetExtLinux};
use enigo::Key;

pub(super) fn clipboard_sequence_number() -> Option<u32> {
    None
}

pub(super) fn set_transient(clipboard: &mut Clipboard, text: &str) -> Result<(), arboard::Error> {
    clipboard.set().exclude_from_history().text(text.to_string())
}

pub(super) fn restore(clipboard: &mut Clipboard, previous: String, _: Option<u32>) -> Result<(), arboard::Error> {
    clipboard.set_text(previous)
}

pub(super) fn modifier() -> Key {
    Key::Control
}

pub(super) fn letter(value: char) -> Key {
    Key::Unicode(value)
}

pub(super) fn chord(keys: &[Key], last: Key) -> Result<(), String> {
    super::chord_on_input_thread(keys, last)
}

pub(super) fn shift_insert() -> Result<(), String> {
    chord(&[Key::Shift], Key::Insert)
}
