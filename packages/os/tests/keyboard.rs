#![cfg(target_os = "linux")]

mod support;

use speechify_os::keys::Keyboard;
use support::App;

fn held_while(app: &App, key: &str) -> Vec<String> {
    app.press(key);
    let held = Keyboard::new().pressed();
    app.release(key);
    held
}

#[test]
fn held_keys_are_reported_by_the_names_shortcut_settings_use() {
    let _serial = support::serial();
    let app = App::open("Editor", "Keys");
    let keyboard = Keyboard::default();
    assert!(keyboard.available());
    assert!(keyboard.pressed().is_empty());
    for (key, name) in [
        ("Control_L", "Left Ctrl"),
        ("Control_R", "Right Ctrl"),
        ("Shift_L", "Left Shift"),
        ("Shift_R", "Right Shift"),
        ("Alt_L", "Left Alt"),
        ("Alt_R", "Right Alt"),
        ("ISO_Level3_Shift", "Right Alt"),
        ("Super_L", "Left Meta"),
        ("Super_R", "Right Meta"),
        ("space", "Space"),
        ("Return", "Enter"),
        ("Escape", "Escape"),
        ("Tab", "Tab"),
        ("a", "A"),
        ("5", "5"),
        ("F5", "F5"),
        ("Left", "Other"),
    ] {
        assert_eq!(held_while(&app, key), vec![name.to_string()], "{key}");
    }
    let unmapped = app.unmapped_keycode();
    app.press_code(unmapped);
    assert_eq!(keyboard.pressed(), vec!["Other".to_string()]);
    app.release_code(unmapped);
    app.press("Caps_Lock");
    app.press("Shift_R");
    let mut held = keyboard.pressed();
    held.sort();
    assert_eq!(held, vec!["CapsLock".to_string(), "Right Shift".to_string()]);
    app.release("Shift_R");
    app.release("Caps_Lock");
    app.press("Caps_Lock");
    app.release("Caps_Lock");
    assert!(keyboard.pressed().is_empty());
}

#[test]
fn access_stays_granted_where_no_permission_is_needed() {
    let _serial = support::serial();
    support::display();
    let mut keyboard = Keyboard::new();
    assert!(keyboard.refresh_access());
    assert!(keyboard.available());
}
