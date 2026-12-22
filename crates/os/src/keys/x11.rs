use speechify_core::{Key, KeyEvent, Result};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt, Device, EventMask, XIEventMask};

const RIGHT_SHIFT: u32 = 62;
const RIGHT_CONTROL: u32 = 105;
const RIGHT_ALT: u32 = 108;

pub fn listen() -> Result<Receiver<KeyEvent>> {
    let (server, screen) =
        x11rb::connect(None).map_err(|error| format!("cannot read the keyboard, which needs X11 on Linux: {error}"))?;
    let root = server.setup().roots[screen].root;
    server.xinput_xi_query_version(2, 2)?.reply()?;
    let raw_keys = EventMask {
        deviceid: Device::ALL_MASTER.into(),
        mask: vec![XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE],
    };
    server.xinput_xi_select_events(root, &[raw_keys])?.check()?;
    let (sender, keys) = channel();
    std::thread::spawn(move || {
        while let Ok(event) = server.wait_for_event() {
            let at = Instant::now();
            let (code, down) = match event {
                Event::XinputRawKeyPress(press) => (press.detail, true),
                Event::XinputRawKeyRelease(release) => (release.detail, false),
                _ => continue,
            };
            let Some(key) = key(code) else { continue };
            if sender.send(KeyEvent { key, down, at }).is_err() {
                return;
            }
        }
    });
    Ok(keys)
}

fn key(code: u32) -> Option<Key> {
    match code {
        RIGHT_SHIFT => Some(Key::RightShift),
        RIGHT_ALT => Some(Key::RightAlt),
        RIGHT_CONTROL => Some(Key::RightControl),
        _ => None,
    }
}
