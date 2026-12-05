#![cfg(target_os = "linux")]

mod support;

use speechify_os::typing::{self, PasteKeys};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use support::{clipboard_text, eventually, App, Copier};

fn target() -> App {
    let app = App::open("Editor", "Notes");
    app.react("v", || Some(format!("pasted:{}", clipboard_text().unwrap_or_default())));
    app
}

#[test]
fn paste_types_with_the_requested_keys_then_restores_the_clipboard() {
    let _serial = support::serial();
    let app = target();
    for (keys, chord) in [
        (
            PasteKeys::Standard,
            vec!["+Control_L", "+v", "pasted:dictated text", "-v", "-Control_L"],
        ),
        (
            PasteKeys::WithShift,
            vec![
                "+Control_L",
                "+Shift_L",
                "+v",
                "pasted:dictated text",
                "-v",
                "-Shift_L",
                "-Control_L",
            ],
        ),
        (
            PasteKeys::ShiftInsert,
            vec!["+Shift_L", "+Insert", "-Insert", "-Shift_L"],
        ),
    ] {
        typing::copy("what was there").unwrap();
        app.calm();
        app.react("v", || Some(format!("pasted:{}", clipboard_text().unwrap_or_default())));
        typing::paste("dictated text", keys, 200).unwrap();
        app.wait_until_seen(chord.last().unwrap());
        assert_eq!(app.seen(), chord, "{keys:?}");
        eventually("the clipboard to be restored", || {
            clipboard_text().as_deref() == Some("what was there")
        });
    }
}

#[test]
fn a_copy_made_after_pasting_is_kept() {
    let _serial = support::serial();
    let app = target();
    typing::copy("before").unwrap();
    typing::paste("dictated", PasteKeys::Standard, 300).unwrap();
    app.wait_until_seen("pasted:dictated");
    let mut copier = Copier::new();
    copier.copy("copied by the user");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(clipboard_text().as_deref(), Some("copied by the user"));
    typing::copy("explicit copy").unwrap();
    assert_eq!(clipboard_text().as_deref(), Some("explicit copy"));
}

#[test]
fn overlapping_pastes_restore_what_was_there_before_the_first() {
    let _serial = support::serial();
    let app = target();
    typing::copy("original").unwrap();
    typing::paste("first", PasteKeys::Standard, 400).unwrap();
    typing::paste("second", PasteKeys::Standard, 100).unwrap();
    app.wait_until_seen("pasted:second");
    eventually("the original clipboard", || {
        clipboard_text().as_deref() == Some("original")
    });
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(clipboard_text().as_deref(), Some("original"));
}

#[test]
fn an_empty_clipboard_keeps_the_dictation() {
    let _serial = support::serial();
    let owner = App::open("Owner", "Closed");
    owner.offer_clipboard(b"gone");
    drop(owner);
    let app = target();
    assert_eq!(clipboard_text(), None);
    typing::paste("kept", PasteKeys::Standard, 50).unwrap();
    app.wait_until_seen("pasted:kept");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(clipboard_text().as_deref(), Some("kept"));
}

#[test]
fn pasting_waits_for_shortcut_keys_to_be_let_go() {
    let _serial = support::serial();
    let app = target();
    typing::copy("before").unwrap();
    app.press("Control_R");
    let held = typing::paste("never typed", PasteKeys::Standard, 50);
    app.release("Control_R");
    assert_eq!(held.unwrap_err(), "Release the shortcut keys, then try pasting again.");
    assert_eq!(clipboard_text().as_deref(), Some("before"));
    assert!(!app.seen().contains(&"+v".to_string()));
}

#[test]
fn a_clipboard_change_before_the_keys_are_sent_stops_the_paste() {
    let _serial = support::serial();
    let app = target();
    typing::copy("before").unwrap();
    let presser = App::open("Presser", "Keys");
    let watcher = App::open("Watcher", "Clipboard");
    let (taken, held) = std::sync::mpsc::channel();
    let mut copier = Some(Copier::new());
    watcher.on_clipboard_taken(move || {
        if clipboard_text().as_deref() == Some("dictated") {
            presser.press("Shift_R");
            let mut copier = copier.take().unwrap();
            copier.copy("someone else");
            let _ = taken.send((presser.keycode_of("Shift_R"), copier));
        }
    });
    let releaser = App::open("Releaser", "Keys");
    let releasing = std::thread::spawn(move || {
        let (shift, copier) = held
            .recv_timeout(Duration::from_secs(10))
            .expect("the paste never took the clipboard");
        std::thread::sleep(Duration::from_millis(100));
        releaser.release_code(shift);
        copier
    });
    app.focus();
    let result = typing::paste("dictated", PasteKeys::Standard, 50);
    let _copier = releasing.join().unwrap();
    assert_eq!(
        result.unwrap_err(),
        "The clipboard changed before pasting. Try pasting the dictation again."
    );
    assert!(!app.seen().iter().any(|seen| seen.starts_with("pasted:")));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(clipboard_text().as_deref(), Some("someone else"));
}

#[test]
fn unreadable_clipboard_text_is_reported_as_busy() {
    let _serial = support::serial();
    let app = target();
    app.offer_clipboard(&[0xff, 0xfe, 0xfd]);
    let error = typing::paste("dictated", PasteKeys::Standard, 50).unwrap_err();
    assert!(error.starts_with("The clipboard is busy: "), "{error}");
    assert!(!app.seen().contains(&"+v".to_string()));
}

#[test]
fn selection_copies_the_selected_text_and_restores_the_clipboard() {
    let _serial = support::serial();
    let app = target();
    typing::copy("before").unwrap();
    let copier = Arc::new(Mutex::new(Copier::new()));
    let selected = copier.clone();
    app.react("c", move || {
        selected.lock().unwrap().copy("the selected words");
        None
    });
    assert_eq!(typing::selection(), "the selected words");
    assert_eq!(clipboard_text().as_deref(), Some("before"));
    assert!(app.seen().contains(&"+Control_L".to_string()));
}

#[test]
fn selection_is_empty_when_nothing_is_selected() {
    let _serial = support::serial();
    let app = target();
    typing::copy("before").unwrap();
    assert_eq!(typing::selection(), "");
    assert!(app.seen().contains(&"+c".to_string()));
    assert_eq!(clipboard_text().as_deref(), Some("before"));
}

#[test]
fn selection_yields_to_an_explicit_copy() {
    let _serial = support::serial();
    let app = target();
    typing::copy("before").unwrap();
    app.react("c", || {
        std::thread::spawn(|| typing::copy("copied from the history page").unwrap());
        None
    });
    assert_eq!(typing::selection(), "");
    eventually("the explicit copy", || {
        clipboard_text().as_deref() == Some("copied from the history page")
    });
}

#[test]
fn selection_and_enter_wait_for_held_keys() {
    let _serial = support::serial();
    let app = target();
    app.press("Alt_L");
    assert_eq!(typing::selection(), "");
    typing::press_enter();
    app.release("Alt_L");
    assert!(!app.seen().contains(&"+c".to_string()));
    assert!(!app.seen().contains(&"+Return".to_string()));
}

#[test]
fn press_enter_sends_return_to_the_focused_app() {
    let _serial = support::serial();
    let app = target();
    typing::press_enter();
    app.wait_until_seen("-Return");
    assert_eq!(app.seen(), vec!["+Return", "-Return"]);
}

#[test]
fn selection_is_empty_when_the_clipboard_cannot_be_read() {
    let _serial = support::serial();
    let app = target();
    app.offer_clipboard(&[0xff, 0xfe]);
    assert_eq!(typing::selection(), "");
    assert!(!app.seen().contains(&"+c".to_string()));
    let owner = App::open("Owner", "Bytes");
    let unreadable = App::open("Unreadable", "Copies bytes");
    let mut owner = Some(owner);
    unreadable.react("c", move || {
        if let Some(owner) = owner.take() {
            owner.offer_clipboard(&[0xfe, 0xff]);
            std::mem::forget(owner);
        }
        None
    });
    typing::copy("readable").unwrap();
    assert_eq!(typing::selection(), "");
    assert!(unreadable.seen().contains(&"+c".to_string()));
}
