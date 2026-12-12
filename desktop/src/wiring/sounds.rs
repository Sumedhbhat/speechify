use super::Desktop;
use speechify_application::services::Sounds;
use speechify_core::audio::{self, Chime};
use speechify_os::{capture, sound};

impl Sounds for Desktop {
    fn chime(&mut self, chime: Chime) {
        capture::play(move |rate| audio::chime(chime, rate));
    }

    fn mute(&mut self, on: bool) {
        sound::mute(on);
        self.muted = on;
    }
}
