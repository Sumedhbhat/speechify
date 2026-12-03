#[cfg(target_os = "macos")]
#[test]
fn worker_cannot_enter_native_keyboard_layout_lookup() {
    let result = std::thread::spawn(|| super::chord_on_input_thread(&[], enigo::Key::Unicode('v')))
        .join()
        .unwrap();
    assert_eq!(result.unwrap_err(), "Keyboard input must run on the macOS main thread.");
}

use super::*;

#[test]
fn shortcut_letters_are_keys_instead_of_inserted_text() {
    #[cfg(windows)]
    assert_eq!(letter('v'), Key::Other(0x56));
    #[cfg(not(windows))]
    assert_eq!(letter('v'), Key::Unicode('v'));
}

#[test]
fn restore_requires_our_generation_contents_and_sequence() {
    let pending = Pending {
        generation: 4,
        text: "dictation".into(),
        previous: Some("before".into()),
        stamp: Some(12),
    };
    assert!(restore_matches(&pending, 4, Some("dictation"), Some(12)));
    assert!(!restore_matches(&pending, 5, Some("dictation"), Some(12)));
    assert!(!restore_matches(&pending, 4, Some("new copy"), Some(12)));
    assert!(!restore_matches(&pending, 4, None, Some(12)));
    // Copying identical text still changes the Windows sequence number.
    assert!(!restore_matches(&pending, 4, Some("dictation"), Some(13)));
}

#[test]
fn overlapping_pastes_restore_the_original_but_preserve_new_copies() {
    let pending = Pending {
        generation: 2,
        text: "first dictation".into(),
        previous: Some("original clipboard".into()),
        stamp: Some(10),
    };
    assert_eq!(
        previous_text(Some(&pending), 2, Some("first dictation".into()), Some(10)).as_deref(),
        Some("original clipboard")
    );
    assert_eq!(
        previous_text(Some(&pending), 2, Some("user copy".into()), Some(11)).as_deref(),
        Some("user copy")
    );
    assert_eq!(
        previous_text(Some(&pending), 2, Some("first dictation".into()), Some(11)).as_deref(),
        Some("first dictation")
    );
    assert_eq!(
        previous_text(None, 3, Some("explicit copy".into()), Some(12)).as_deref(),
        Some("explicit copy")
    );
}

#[test]
fn text_only_platforms_still_check_contents() {
    let pending = Pending {
        generation: 1,
        text: "text".into(),
        previous: None,
        stamp: None,
    };
    assert!(restore_matches(&pending, 1, Some("text"), None));
    assert!(!restore_matches(&pending, 1, Some("different"), None));
}
