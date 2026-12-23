use enigo::{Direction, Enigo, Key as Pressed, Keyboard, Settings};
use speechify_core::{Key, KeyEvent};
use std::{sync::mpsc::Receiver, time::Duration};

const TAPS: usize = 50;

#[test]
#[ignore = "presses real keys; run it with `moon run e2e:keyboard`"]
fn every_quick_tap_of_a_real_key_arrives_in_order() {
    let keys = speechify_os::listen().unwrap();
    let mut keyboard = Enigo::new(&Settings::default()).unwrap();
    wait_until_heard(&keys, &mut keyboard);
    for (pressed, expected) in [
        (Pressed::RShift, Key::RightShift),
        (Pressed::RControl, Key::RightControl),
    ] {
        for _ in 0..TAPS {
            tap(&mut keyboard, pressed);
        }
        for tap in 0..TAPS {
            for down in [true, false] {
                let event = keys
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap_or_else(|_| panic!("tap {tap} of {expected:?} never arrived"));
                assert_eq!((event.key, event.down), (expected, down), "tap {tap}");
            }
        }
    }
}

fn wait_until_heard(keys: &Receiver<KeyEvent>, keyboard: &mut Enigo) {
    for _ in 0..TAPS {
        tap(keyboard, Pressed::RShift);
        if keys.recv_timeout(Duration::from_millis(100)).is_ok() {
            while keys.recv_timeout(Duration::from_millis(500)).is_ok() {}
            return;
        }
    }
    panic!("the listener never heard a key");
}

fn tap(keyboard: &mut Enigo, key: Pressed) {
    keyboard.key(key, Direction::Press).unwrap();
    keyboard.key(key, Direction::Release).unwrap();
}
