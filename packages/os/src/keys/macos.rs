use super::Keyboard;
pub(super) use device_query::DeviceState;

/// Check without prompting. A denied app should keep retrying quietly, not
/// create a new system permission prompt every time it polls.
fn accessibility_trusted() -> bool {
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }
    unsafe { AXIsProcessTrusted() }
}

pub(super) fn open() -> Option<DeviceState> {
    if !accessibility_trusted() {
        return None;
    }
    if crate::is_wayland() {
        None
    } else {
        DeviceState::checked_new()
    }
}

pub(super) fn refresh(keyboard: &mut Keyboard) {
    let trusted = accessibility_trusted();
    if trusted != keyboard.available() {
        *keyboard = Keyboard::new();
    }
}

pub(super) fn pressed(state: &DeviceState) -> Vec<String> {
    state
        .query_keymap()
        .iter()
        .map(|key| super::key_name(&format!("{key:?}")))
        .collect()
}
