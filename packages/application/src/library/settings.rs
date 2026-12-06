use super::{Library, Rule, Settings};
use crate::shortcuts::Tracker;
use speechify_core::Result;

impl Library {
    pub fn settings(&self) -> Settings {
        self.store().settings()
    }

    pub fn save_settings(&self, settings: &Settings, launch_at_login: impl FnOnce(bool) -> Result<()>) -> Result<()> {
        Tracker::new(&settings.hotkeys)?;
        launch_at_login(settings.launch_at_login)?;
        self.store().save_settings(settings)
    }

    pub fn rules(&self) -> Vec<Rule> {
        self.store().rules()
    }

    pub fn save_rules(&self, rules: &[Rule]) -> Result<()> {
        self.store().save_rules(rules)
    }
}
