#![cfg(target_os = "linux")]

mod support;

use speechify_os::typing::{self, PasteKeys};
use std::time::Duration;
use support::clipboard_text;

#[test]
fn keys_that_cannot_be_sent_are_reported_and_the_clipboard_is_restored() {
    let _serial = support::serial();
    support::display_without_key_injection();
    typing::copy("before").unwrap();
    let error = typing::paste("dictated", PasteKeys::Standard, 50).unwrap_err();
    assert!(error.starts_with("Could not send keys to the app: "), "{error}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(clipboard_text().as_deref(), Some("before"));
    assert_eq!(typing::selection(), "");
    assert_eq!(clipboard_text().as_deref(), Some("before"));
    typing::press_enter();
}
