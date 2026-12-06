use std::cell::Cell;
use std::process::Command;

#[derive(Clone, Copy)]
enum Backend {
    PipeWire,
    Pulse,
}

thread_local! {
    static PREVIOUS: Cell<Option<(Backend, bool)>> = const { Cell::new(None) };
}

fn set(backend: Backend, on: bool) -> bool {
    let value = if on { "1" } else { "0" };
    let mut command = match backend {
        Backend::PipeWire => {
            let mut command = Command::new("wpctl");
            command.args(["set-mute", "@DEFAULT_AUDIO_SINK@", value]);
            command
        }
        Backend::Pulse => {
            let mut command = Command::new("pactl");
            command.args(["set-sink-mute", "@DEFAULT_SINK@", value]);
            command
        }
    };
    command.status().is_ok_and(|status| status.success())
}

fn current(backend: Backend) -> Option<bool> {
    let output = match backend {
        Backend::PipeWire => Command::new("wpctl")
            .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
            .output(),
        Backend::Pulse => Command::new("pactl")
            .env("LC_ALL", "C")
            .args(["get-sink-mute", "@DEFAULT_SINK@"])
            .output(),
    }
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    match backend {
        Backend::PipeWire => pipewire_muted(&text),
        Backend::Pulse => super::parse::parse_boolean(text.trim().strip_prefix("Mute:")?),
    }
}

pub fn mute(on: bool) {
    PREVIOUS.with(|previous| {
        if !on {
            if let Some((backend, value)) = previous.take() {
                set(backend, value);
            }
        } else if previous.get().is_none() {
            for backend in [Backend::PipeWire, Backend::Pulse] {
                if let Some(value) = current(backend) {
                    if set(backend, true) {
                        previous.set(Some((backend, value)));
                        break;
                    }
                }
            }
        }
    });
}

fn pipewire_muted(value: &str) -> Option<bool> {
    let mut words = value.trim().strip_prefix("Volume:")?.split_whitespace();
    words.next()?.parse::<f32>().ok()?;
    match (words.next(), words.next()) {
        (Some("[MUTED]"), None) => Some(true),
        (None, None) => Some(false),
        _ => None,
    }
}
