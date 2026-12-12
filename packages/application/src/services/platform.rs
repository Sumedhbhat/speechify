use super::{AudioFiles, Clipboard, FocusedApp, Microphone, Overlay, Paster, Sounds, Time};

pub trait Platform: Microphone + FocusedApp + Paster + Clipboard + Sounds + Overlay + AudioFiles + Time {}

impl<T: Microphone + FocusedApp + Paster + Clipboard + Sounds + Overlay + AudioFiles + Time> Platform for T {}
