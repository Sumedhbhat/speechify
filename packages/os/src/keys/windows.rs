use super::Keyboard;
pub(super) use device_query::DeviceState;

pub(super) fn open() -> Option<DeviceState> {
    if crate::is_wayland() {
        None
    } else {
        DeviceState::checked_new()
    }
}

pub(super) fn refresh(_: &mut Keyboard) {}

pub(super) fn pressed(state: &DeviceState) -> Vec<String> {
    state
        .query_keymap()
        .iter()
        .map(|key| super::key_name(&format!("{key:?}")))
        .collect()
}
