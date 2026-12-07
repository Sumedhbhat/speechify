use speechify_application::services::{AudioFiles, Bar, Clipboard, Focus, FocusedApp, Microphone};
use speechify_application::services::{Overlay, Paster, Sounds, Time};
use speechify_application::Result;
use speechify_core::audio::{tone, Chime};
use speechify_core::context::{PasteKeys, Target};
use speechify_core::store::Clock;
use std::cell::{RefCell, RefMut};
use std::rc::Rc;

pub const EPOCH: i64 = 1_800_000_000;

pub struct Desk {
    pub log: Vec<String>,
    pub bars: Vec<Bar>,
    pub pastes: Vec<(String, PasteKeys, u64)>,
    pub audio: Vec<f32>,
    pub recorded_from: Vec<usize>,
    pub focus: Focus,
    pub now: u64,
    pub mic_error: Option<String>,
    pub paste_error: Option<String>,
    pub copy_error: Option<String>,
    pub saved: Vec<(String, usize)>,
    pub save_fails: bool,
    pub selected: String,
    pub selection_reads: u32,
    pub target: Target,
}

impl Default for Desk {
    fn default() -> Self {
        Desk {
            log: Vec::new(),
            bars: Vec::new(),
            pastes: Vec::new(),
            audio: tone(2000, 0.3),
            recorded_from: Vec::new(),
            focus: Focus::Editable,
            now: 0,
            mic_error: None,
            paste_error: None,
            copy_error: None,
            saved: Vec::new(),
            save_fails: false,
            selected: "selected words".into(),
            selection_reads: 0,
            target: slack(),
        }
    }
}

pub fn slack() -> Target {
    target("Slack", "slack.exe", "general")
}

pub fn target(app: &str, process: &str, title: &str) -> Target {
    Target {
        app: app.into(),
        process: process.into(),
        title: title.into(),
    }
}

#[derive(Clone, Default)]
pub struct Fake(Rc<RefCell<Desk>>);

impl Fake {
    pub fn desk(&self) -> RefMut<'_, Desk> {
        self.0.borrow_mut()
    }
}

impl Microphone for Fake {
    fn start_capture(&mut self, microphone: &str) -> Result<()> {
        let mut desk = self.desk();
        desk.log.push(format!("start:{microphone}"));
        desk.mic_error.clone().map_or(Ok(()), Err)
    }
    fn stop_capture(&mut self) -> Vec<f32> {
        let mut desk = self.desk();
        desk.log.push("stop".into());
        desk.audio.clone()
    }
    fn recorded(&mut self, from: usize) -> Vec<f32> {
        let mut desk = self.desk();
        desk.recorded_from.push(from);
        desk.audio.get(from..).unwrap_or_default().to_vec()
    }
}

impl FocusedApp for Fake {
    fn target(&mut self) -> Target {
        self.desk().target.clone()
    }
    fn focus(&mut self) -> Focus {
        self.desk().focus
    }
    fn selection(&mut self) -> String {
        let mut desk = self.desk();
        desk.selection_reads += 1;
        desk.selected.clone()
    }
}

impl Paster for Fake {
    fn paste(&mut self, text: &str, keys: PasteKeys, restore_ms: u64) -> Result<()> {
        let mut desk = self.desk();
        desk.log.push(format!("paste:{text}"));
        desk.pastes.push((text.into(), keys, restore_ms));
        desk.paste_error.clone().map_or(Ok(()), Err)
    }
    fn press_enter(&mut self) {
        self.desk().log.push("enter".into());
    }
}

impl Clipboard for Fake {
    fn copy(&mut self, text: &str) -> Result<()> {
        let mut desk = self.desk();
        desk.log.push(format!("copy:{text}"));
        desk.copy_error.clone().map_or(Ok(()), Err)
    }
}

impl Sounds for Fake {
    fn chime(&mut self, chime: Chime) {
        self.desk().log.push(format!("chime:{chime:?}"));
    }
    fn mute(&mut self, on: bool) {
        self.desk().log.push(format!("mute:{on}"));
    }
}

impl Overlay for Fake {
    fn show(&mut self, bar: Bar) {
        self.desk().bars.push(bar);
    }
}

impl AudioFiles for Fake {
    fn save_audio(&mut self, name: &str, samples: &[f32]) -> Result<()> {
        let mut desk = self.desk();
        if desk.save_fails {
            return Err("disk full".into());
        }
        desk.saved.push((name.into(), samples.len()));
        Ok(())
    }
    fn load_audio(&self, name: &str) -> Result<Vec<f32>> {
        self.0.borrow_mut().log.push(format!("load:{name}"));
        Ok(tone(1000 + name.len(), 0.3))
    }
    fn delete_audio(&mut self, name: &str) {
        self.desk().log.push(format!("delete:{name}"));
    }
}

impl Time for Fake {
    fn clock(&self) -> Clock {
        let now = self.0.borrow().now;
        Clock {
            now: EPOCH + now as i64 / 1000,
            offset_min: 330,
        }
    }
    fn monotonic_ms(&self) -> u64 {
        self.0.borrow().now
    }
}
