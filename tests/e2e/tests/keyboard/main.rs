use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use speechify_core::KeyEvent;
use std::{sync::mpsc::Receiver, time::Duration};

const TAPS: usize = 50;

#[test]
#[ignore = "presses real keys; run it with `moon run e2e:keyboard`"]
fn every_quick_tap_of_a_real_key_arrives_in_order() {
    let keys = speechify_os::listen().unwrap();
    let mut keyboard = Enigo::new(&Settings::default()).unwrap();
    wait_until_heard(&keys, &mut keyboard);
    for _ in 0..TAPS {
        tap(&mut keyboard, Key::RShift);
    }
    for tap in 0..TAPS {
        for down in [true, false] {
            let event = keys
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_else(|_| panic!("tap {tap} never arrived"));
            assert_eq!(event.down, down, "tap {tap}");
        }
    }
}

fn wait_until_heard(keys: &Receiver<KeyEvent>, keyboard: &mut Enigo) {
    for _ in 0..TAPS {
        tap(keyboard, Key::RShift);
        if keys.recv_timeout(Duration::from_millis(100)).is_ok() {
            while keys.recv_timeout(Duration::from_millis(500)).is_ok() {}
            return;
        }
    }
    panic!("the listener never heard a key");
}

fn tap(keyboard: &mut Enigo, key: Key) {
    keyboard.key(key, Direction::Press).unwrap();
    keyboard.key(key, Direction::Release).unwrap();
}
