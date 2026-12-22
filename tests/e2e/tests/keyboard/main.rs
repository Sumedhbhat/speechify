use enigo::{Direction, Enigo, Key as Pressed, Keyboard, Settings};
use speechify_core::Key;
use std::time::Duration;

const TAPS: usize = 50;

#[test]
#[ignore = "presses real keys; run it with `moon run e2e:keyboard`"]
fn every_quick_tap_of_a_real_key_arrives_in_order() {
    let keys = speechify_os::listen().unwrap();
    let mut keyboard = Enigo::new(&Settings::default()).unwrap();
    for (pressed, expected) in [
        (Pressed::RShift, Key::RightShift),
        (Pressed::RControl, Key::RightControl),
    ] {
        for _ in 0..TAPS {
            keyboard.key(pressed, Direction::Press).unwrap();
            keyboard.key(pressed, Direction::Release).unwrap();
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
