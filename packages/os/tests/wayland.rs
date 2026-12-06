#![cfg(target_os = "linux")]

mod support;

use speechify_os::keys::Keyboard;
use speechify_os::typing::{self, PasteKeys};

fn wayland() {
    support::display();
    std::env::set_var("XDG_SESSION_TYPE", "Wayland");
}

#[test]
fn keys_are_not_read_in_a_wayland_session() {
    wayland();
    assert!(speechify_os::is_wayland());
    assert!(!Keyboard::new().available());
}

#[test]
fn dictation_is_left_on_the_clipboard_instead_of_typed() {
    let _serial = support::serial();
    wayland();
    assert_eq!(
        typing::paste("hello there", PasteKeys::Standard, 50).unwrap_err(),
        "Speechify can't type into apps on Wayland yet. Your text is on the clipboard: paste it with Ctrl+V."
    );
    assert_eq!(support::clipboard_text().as_deref(), Some("hello there"));
    assert_eq!(typing::selection(), "");
}
