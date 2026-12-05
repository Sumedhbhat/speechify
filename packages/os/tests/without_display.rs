#![cfg(target_os = "linux")]

use speechify_os::keys::Keyboard;
use speechify_os::typing::{self, PasteKeys};
use speechify_os::{focus, is_wayland};

fn no_display() {
    std::env::remove_var("DISPLAY");
    std::env::remove_var("WAYLAND_DISPLAY");
    std::env::set_var("XDG_SESSION_TYPE", "x11");
}

#[test]
fn keys_cannot_be_read() {
    no_display();
    let mut keyboard = Keyboard::new();
    assert!(!keyboard.available());
    assert!(!keyboard.refresh_access());
    assert!(keyboard.pressed().is_empty());
    assert!(!is_wayland());
}

#[test]
fn typing_explains_what_is_missing() {
    no_display();
    assert!(typing::copy("text")
        .unwrap_err()
        .starts_with("The clipboard is unavailable: "));
    assert_eq!(
        typing::paste("text", PasteKeys::Standard, 50).unwrap_err(),
        "Speechify cannot read the keyboard. Check desktop and Accessibility permissions."
    );
    assert_eq!(typing::selection(), "");
    typing::press_enter();
}

#[test]
fn there_is_no_active_window() {
    no_display();
    assert_eq!(focus::active_window(), None);
}
