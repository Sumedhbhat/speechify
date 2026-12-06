use self::platform::DeviceState;
use std::marker::PhantomData;
use std::rc::Rc;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod windows;

#[cfg(target_os = "linux")]
use self::linux as platform;
#[cfg(target_os = "macos")]
use self::macos as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use self::windows as platform;

/// Reads global key state by polling, which works without installing a
/// keyboard hook and can never miss a key-up.
pub struct Keyboard {
    state: Option<DeviceState>,
    _thread: PhantomData<Rc<()>>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self::new()
    }
}

impl Keyboard {
    pub fn new() -> Keyboard {
        // Not available in a Wayland session or without an X display.
        Keyboard {
            state: platform::open(),
            _thread: PhantomData,
        }
    }

    pub fn available(&self) -> bool {
        self.state.is_some()
    }

    pub fn refresh_access(&mut self) -> bool {
        platform::refresh(self);
        self.available()
    }

    /// The keys currently held, by the names the shortcut settings use
    /// ("Left Ctrl", "Right Shift", "Space", "A", "F5"). Modifiers carry
    /// their side. Keys with no name here are reported as "Other".
    pub fn pressed(&self) -> Vec<String> {
        let Some(state) = &self.state else {
            return vec![];
        };
        platform::pressed(state)
    }
}

fn key_name(code: &str) -> String {
    match code {
        "LControl" | "Control_L" => "Left Ctrl".into(),
        "RControl" | "Control_R" => "Right Ctrl".into(),
        "LShift" | "Shift_L" => "Left Shift".into(),
        "RShift" | "Shift_R" => "Right Shift".into(),
        "LAlt" | "LOption" | "Alt_L" => "Left Alt".into(),
        "RAlt" | "ROption" | "Alt_R" | "ISO_Level3_Shift" => "Right Alt".into(),
        "LMeta" | "Command" | "Super_L" | "Meta_L" => "Left Meta".into(),
        "RMeta" | "RCommand" | "Super_R" | "Meta_R" => "Right Meta".into(),
        "space" => "Space".into(),
        "Return" => "Enter".into(),
        "Caps_Lock" => "CapsLock".into(),
        "Space" | "Escape" | "CapsLock" | "Enter" | "Tab" => code.into(),
        _ => {
            let code = code
                .strip_prefix("Key")
                .filter(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
                .unwrap_or(code);
            let function = code
                .strip_prefix('F')
                .filter(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()));
            if function.is_some() || (code.len() == 1 && code.as_bytes()[0].is_ascii_alphanumeric()) {
                code.to_ascii_uppercase()
            } else {
                "Other".into()
            }
        }
    }
}
