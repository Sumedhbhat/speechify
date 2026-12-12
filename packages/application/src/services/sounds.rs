use speechify_core::audio::Chime;

pub trait Sounds {
    fn chime(&mut self, chime: Chime);
    fn mute(&mut self, on: bool);
}
