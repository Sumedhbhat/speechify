use clipboard::{restore_matches, with_clipboard};
use enigo::{Direction, Enigo, Key, Keyboard as _, Settings};
use std::time::Duration;

mod clipboard;
#[cfg(not(any(windows, target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(not(any(windows, target_os = "macos")))]
use self::linux as platform;
#[cfg(target_os = "macos")]
use self::macos as platform;
#[cfg(windows)]
use self::windows as platform;

pub use clipboard::copy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteKeys {
    Standard,
    WithShift,
    ShiftInsert,
}

fn chord_on_input_thread(keys: &[Key], last: Key) -> Result<(), String> {
    let failed = |e: enigo::InputError| format!("Could not send keys to the app: {e}");
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| format!("Could not send keys to the app: {e}"))?;
    let mut pressed = Vec::new();
    let result = (|| {
        for key in keys {
            enigo.key(*key, Direction::Press).map_err(failed)?;
            pressed.push(*key);
        }
        enigo.key(last, Direction::Click).map_err(failed)
    })();
    for key in pressed.iter().rev() {
        let _ = enigo.key(*key, Direction::Release);
    }
    result
}

/// A timed-out wait must not inject a chord with the user's modifiers held.
fn wait_for_release() -> Result<(), String> {
    let keyboard = crate::keys::Keyboard::new();
    if !keyboard.available() {
        return Err("Speechify cannot read the keyboard. Check desktop and Accessibility permissions.".into());
    }
    for _ in 0..40 {
        if !keyboard.pressed().iter().any(|key| {
            ["Ctrl", "Alt", "Shift", "Meta"]
                .iter()
                .any(|modifier| key.ends_with(modifier))
        }) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Err("Release the shortcut keys, then try pasting again.".into())
}

/// Pastes `text` into the focused application, then puts the previous
/// clipboard text back after `restore_ms` unless the user has copied
/// something else in the meantime.
pub fn paste(text: &str, keys: PasteKeys, restore_ms: u64) -> Result<(), String> {
    if crate::is_wayland() {
        copy(text)?;
        return Err(
            "Speechify can't type into apps on Wayland yet. Your text is on the clipboard: paste it with Ctrl+V."
                .into(),
        );
    }
    wait_for_release()?;
    let generation = with_clipboard(|state| state.begin(text))?;
    std::thread::sleep(Duration::from_millis(40));
    let result = (|| {
        wait_for_release()?;
        let still_ours = with_clipboard(|state| {
            let current = state.text()?;
            Ok(state.pending.as_ref().is_some_and(|pending| {
                pending.generation == generation
                    && restore_matches(
                        pending,
                        state.generation,
                        current.as_deref(),
                        platform::clipboard_sequence_number(),
                    )
            }))
        })?;
        if !still_ours {
            return Err("The clipboard changed before pasting. Try pasting the dictation again.".into());
        }
        match keys {
            PasteKeys::Standard => platform::chord(&[platform::modifier()], platform::letter('v')),
            PasteKeys::WithShift => platform::chord(&[platform::modifier(), Key::Shift], platform::letter('v')),
            PasteKeys::ShiftInsert => platform::shift_insert(),
        }
    })();
    // Restore even if injection fails. Never let an older job restore over a
    // newer paste or an explicit Copy command from one of our windows.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(restore_ms));
        let _ = with_clipboard(|state| state.restore(generation));
    });
    result?;
    Ok(())
}

/// The text selected in the focused application, read by copying it.
/// The clipboard is restored afterwards. Empty when nothing is selected.
pub fn selection() -> String {
    if crate::is_wayland() {
        return String::new();
    }
    if wait_for_release().is_err() {
        return String::new();
    }
    // A marker distinguishes ignored Copy from a new selection. Use the same
    // backup and generation tracking as paste, including the failure path.
    let marker = format!(
        "Speechify selection {}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let Ok(generation) = with_clipboard(|state| state.begin(&marker)) else {
        return String::new();
    };
    if platform::chord(&[platform::modifier()], platform::letter('c')).is_err() {
        let _ = with_clipboard(|state| state.restore(generation));
        return String::new();
    }
    let mut selected = String::new();
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(25));
        let result = with_clipboard(|state| {
            if state.generation != generation {
                return Ok(Some(String::new()));
            }
            let current = state.text()?;
            if current.as_deref().is_some_and(|text| text != marker) {
                // The target's Copy changed the marker. Restore only while
                // those exact contents are still current.
                if let Some(pending) = &mut state.pending {
                    pending.text = current.clone().unwrap_or_default();
                    pending.stamp = platform::clipboard_sequence_number();
                }
                return Ok(current);
            }
            Ok(None)
        });
        match result {
            Ok(Some(text)) => {
                selected = text;
                break;
            }
            Ok(None) => {}
            Err(_) => break,
        }
    }
    let _ = with_clipboard(|state| state.restore(generation));
    selected
}

pub fn press_enter() {
    std::thread::sleep(Duration::from_millis(80));
    if wait_for_release().is_ok() {
        let _ = platform::chord(&[], Key::Return);
    }
}
