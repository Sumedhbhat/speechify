mod engines;
mod platform;

pub use engines::Models;
pub use platform::{slack, target, Desk, Fake, EPOCH};

use speechify_application::dictation::{Controller, Event};
use speechify_application::library::{Library, Settings};
use speechify_application::services::Bar;
use speechify_application::shortcuts::Bind;
use speechify_core::audio::tone;
use speechify_core::store::{Attempt, Clock, Dictation, Store};
use std::cell::RefMut;

pub fn clock() -> Clock {
    Clock {
        now: EPOCH,
        offset_min: 330,
    }
}

pub fn library(name: &str) -> Library {
    Library::open(&speechify_core::testing::temp_dir(name), clock).unwrap()
}

pub fn store(library: &Library) -> Store {
    Store::open(&library.database()).unwrap()
}

pub fn save(library: &Library, change: impl FnOnce(&mut Settings)) {
    let mut settings = library.settings();
    change(&mut settings);
    library.save_settings(&settings, |_| Ok(())).unwrap();
}

pub fn paused_speech() -> Vec<f32> {
    [tone(4000, 0.3), vec![0.0; 16_000], tone(2000, 0.3)].concat()
}

pub struct Rig {
    pub app: Controller<Fake, Models>,
    pub fake: Fake,
    pub library: Library,
}

pub fn rig(heard: &[&str]) -> Rig {
    rig_on(library("dictation"), heard)
}

pub fn rig_on(library: Library, heard: &[&str]) -> Rig {
    save(&library, |settings| settings.rewrite.enabled = false);
    let fake = Fake::default();
    let app = library
        .controller(fake.clone(), Models::hearing(heard), Vec::new)
        .unwrap();
    Rig { app, fake, library }
}

impl Rig {
    pub fn desk(&self) -> RefMut<'_, Desk> {
        self.fake.desk()
    }

    pub fn wait(&self, ms: u64) {
        self.desk().now += ms;
    }

    pub fn press(&mut self, bind: Bind) {
        self.app.handle(Event::Down(bind));
    }

    pub fn release(&mut self, bind: Bind) {
        self.app.handle(Event::Up(bind));
    }

    pub fn tap(&mut self, bind: Bind) {
        self.press(bind);
        self.app.handle(Event::Released);
    }

    pub fn tick(&mut self) {
        self.app.handle(Event::Tick);
    }

    pub fn dictate(&mut self) {
        self.press(Bind::PushToTalk);
        self.wait(2000);
        self.release(Bind::PushToTalk);
    }

    pub fn set(&self, change: impl FnOnce(&mut Settings)) {
        save(&self.library, change);
    }

    pub fn store(&self) -> Store {
        store(&self.library)
    }

    pub fn last(&self) -> Dictation {
        self.store().last().expect("a saved dictation")
    }

    pub fn history(&self) -> Vec<Dictation> {
        self.store().all().unwrap()
    }

    pub fn attempts(&self) -> Vec<Attempt> {
        self.store().attempts(100).unwrap()
    }

    pub fn log(&self) -> Vec<String> {
        self.desk().log.clone()
    }

    pub fn last_log(&self) -> String {
        self.desk().log.last().cloned().unwrap_or_default()
    }

    pub fn bars(&self) -> Vec<Bar> {
        self.desk().bars.clone()
    }

    pub fn last_bar(&self) -> Bar {
        self.desk().bars.last().cloned().expect("a bar")
    }

    pub fn pasted(&self) -> Vec<String> {
        self.desk().pastes.iter().map(|(text, _, _)| text.clone()).collect()
    }
}

pub fn notice(message: &str, error: bool, undo: bool) -> Bar {
    Bar::Notice {
        message: message.into(),
        error,
        undo,
    }
}

pub fn card(text: &str, message: &str) -> Bar {
    Bar::Card {
        text: text.into(),
        message: message.into(),
    }
}

pub fn listening(command: bool, locked: bool) -> Bar {
    Bar::Listening { command, locked }
}
