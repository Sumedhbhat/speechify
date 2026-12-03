use super::key_name;

#[test]
fn key_codes_map_to_shortcut_names() {
    for (code, name) in [
        ("LControl", "Left Ctrl"),
        ("RControl", "Right Ctrl"),
        ("LShift", "Left Shift"),
        ("RShift", "Right Shift"),
        ("LAlt", "Left Alt"),
        ("ROption", "Right Alt"),
        ("LMeta", "Left Meta"),
        ("RMeta", "Right Meta"),
        ("Command", "Left Meta"),
        ("RCommand", "Right Meta"),
        ("Space", "Space"),
        ("Escape", "Escape"),
        ("CapsLock", "CapsLock"),
        ("Enter", "Enter"),
        ("Tab", "Tab"),
        ("A", "A"),
        ("Z", "Z"),
        ("Key0", "0"),
        ("Key9", "9"),
        ("F1", "F1"),
        ("F12", "F12"),
        ("Left", "Other"),
        ("Numpad1", "Other"),
        ("Keypad", "Other"),
        ("F", "F"),
        ("Fx", "Other"),
        ("Control_L", "Left Ctrl"),
        ("Shift_L", "Left Shift"),
        ("Shift_R", "Right Shift"),
        ("Super_L", "Left Meta"),
        ("Meta_R", "Right Meta"),
        ("Alt_R", "Right Alt"),
        ("ISO_Level3_Shift", "Right Alt"),
        ("Return", "Enter"),
        ("Caps_Lock", "CapsLock"),
        ("space", "Space"),
        ("a", "A"),
        ("0", "0"),
    ] {
        assert_eq!(key_name(code), name, "{code}");
    }
}
