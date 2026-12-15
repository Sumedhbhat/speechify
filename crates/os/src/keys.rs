use device_query::{DeviceQuery, DeviceState, Keycode};
use speechify_core::{Key, Result};

pub struct Keys {
    device: DeviceState,
}

impl Keys {
    pub fn new() -> Result<Keys> {
        let device = DeviceState::checked_new()
            .ok_or("cannot read the keyboard: allow Accessibility on macOS, or run under X11 on Linux")?;
        Ok(Keys { device })
    }

    pub fn held(&self, key: Key) -> bool {
        self.device.get_keys().contains(&keycode(key))
    }
}

fn keycode(key: Key) -> Keycode {
    match key {
        Key::RightShift => Keycode::RShift,
        Key::RightAlt => Keycode::RAlt,
        Key::RightControl => Keycode::RControl,
    }
}
