use std::cell::Cell;
use std::process::Command;

thread_local! {
    static PREVIOUS: Cell<Option<bool>> = const { Cell::new(None) };
}

fn set(on: bool) -> bool {
    Command::new("osascript")
        .args(["-e", &format!("set volume output muted {on}")])
        .status()
        .is_ok_and(|status| status.success())
}

pub fn mute(on: bool) {
    PREVIOUS.with(|previous| {
        if !on {
            if let Some(value) = previous.take() {
                set(value);
            }
        } else if previous.get().is_none() {
            let Ok(output) = Command::new("osascript")
                .args(["-e", "output muted of (get volume settings)"])
                .output()
            else {
                return;
            };
            if output.status.success() {
                if let Some(value) = super::parse::parse_boolean(&String::from_utf8_lossy(&output.stdout)) {
                    if set(true) {
                        previous.set(Some(value));
                    }
                }
            }
        }
    });
}
