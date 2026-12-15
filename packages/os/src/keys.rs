use device_query::{DeviceQuery, DeviceState, Keycode};

pub struct Keys {
    device: DeviceState,
}

impl Default for Keys {
    fn default() -> Keys {
        Keys {
            device: DeviceState::new(),
        }
    }
}

impl Keys {
    pub fn held(&self) -> bool {
        self.device.get_keys().contains(&Keycode::RShift)
    }
}
