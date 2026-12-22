use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::time::Duration;

const TAPS: usize = 50;

#[test]
#[ignore = "presses real keys; run it with `moon run e2e:keyboard`"]
fn every_quick_tap_of_a_real_key_arrives_in_order() {
    let keys = speechify_os::listen().unwrap();
    let mut keyboard = Enigo::new(&Settings::default()).unwrap();
    for _ in 0..TAPS {
        keyboard.key(Key::RShift, Direction::Press).unwrap();
        keyboard.key(Key::RShift, Direction::Release).unwrap();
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
