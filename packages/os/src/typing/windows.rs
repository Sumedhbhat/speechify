use arboard::{Clipboard, SetExtWindows};
use enigo::Key;

pub(super) fn clipboard_sequence_number() -> Option<u32> {
    #[link(name = "user32")]
    extern "system" {
        fn GetClipboardSequenceNumber() -> u32;
    }
    let sequence = unsafe { GetClipboardSequenceNumber() };
    (sequence != 0).then_some(sequence)
}

pub(super) fn set_transient(clipboard: &mut Clipboard, text: &str) -> Result<(), arboard::Error> {
    clipboard
        .set()
        .exclude_from_cloud()
        .exclude_from_history()
        .text(text.to_string())
}

pub(super) fn restore(clipboard: &mut Clipboard, previous: String, stamp: Option<u32>) -> Result<(), arboard::Error> {
    if let Some(stamp) = stamp {
        // arboard 3.7 opens and holds the Win32 clipboard in
        // Set::new. Recheck under that OS lock so another app
        // cannot copy between this check and the restore write.
        let writer = clipboard.set();
        if clipboard_sequence_number() == Some(stamp) {
            writer.text(previous)?;
        }
    }
    Ok(())
}

pub(super) fn modifier() -> Key {
    Key::Control
}

pub(super) fn letter(value: char) -> Key {
    // Windows shortcut keys must be virtual keys even on layouts where the
    // Latin character is absent. Unicode input can become VK_PACKET text.
    Key::Other(value.to_ascii_uppercase() as u32)
}

pub(super) fn chord(keys: &[Key], last: Key) -> Result<(), String> {
    super::chord_on_input_thread(keys, last)
}

pub(super) fn shift_insert() -> Result<(), String> {
    chord(&[Key::Shift], Key::Insert)
}
