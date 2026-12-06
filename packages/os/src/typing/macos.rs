use arboard::{Clipboard, SetExtApple};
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
    Key::Meta
}

pub(super) fn letter(value: char) -> Key {
    Key::Unicode(value)
}

fn on_main_thread() -> bool {
    extern "C" {
        fn pthread_main_np() -> std::ffi::c_int;
    }
    unsafe { pthread_main_np() != 0 }
}

pub(super) fn chord(keys: &[Key], last: Key) -> Result<(), String> {
    // Enigo resolves Unicode shortcut keys through TIS/TSM keyboard-layout
    // APIs. macOS can assert if these run on the dictation worker. Only key
    // injection moves to the main queue; clipboard waits remain on the worker.
    if !on_main_thread() {
        let mut result = Err("Could not dispatch keyboard input.".into());
        dispatch2::DispatchQueue::main().exec_sync(|| result = chord_on_input_thread(keys, last));
        return result;
    }
    chord_on_input_thread(keys, last)
}

fn chord_on_input_thread(keys: &[Key], last: Key) -> Result<(), String> {
    if !on_main_thread() {
        return Err("Keyboard input must run on the macOS main thread.".into());
    }
    super::chord_on_input_thread(keys, last)
}

pub(super) fn shift_insert() -> Result<(), String> {
    chord(&[modifier()], letter('v'))
}
