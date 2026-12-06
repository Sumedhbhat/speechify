use super::Controller;
use crate::services::{Bar, Engines, Focus, Platform};
use speechify_core::context::{categorize, restore_delay_ms, Os, Target};

#[cfg_attr(feature = "fakes", visibility::make(pub))]
fn targets_share_application(focused: &Target, recorded: &Target) -> bool {
    if !focused.process.is_empty() && !recorded.process.is_empty() {
        focused.process.eq_ignore_ascii_case(&recorded.process)
    } else {
        focused.app.eq_ignore_ascii_case(&recorded.app)
    }
}

#[cfg_attr(feature = "fakes", visibility::make(pub))]
fn app_name(target: &Target) -> &str {
    if target.app.is_empty() {
        "that app"
    } else {
        &target.app
    }
}

impl<P: Platform, E: Engines> Controller<P, E> {
    pub(super) fn deliver(&mut self, text: &str, target: &Target, press_enter: bool) -> bool {
        let category = categorize(target, &self.store.rules());
        let os = Os::current();
        let shown = text.trim_end().to_string();
        if !text.is_empty() {
            if !targets_share_application(&self.platform.target(), target) {
                self.platform.show(Bar::Card {
                    text: shown,
                    message: format!("You switched away from {}, so this was not typed", app_name(target)),
                });
                return false;
            }
            if self.platform.focus() == Focus::NotEditable {
                self.platform.show(Bar::Card {
                    text: shown,
                    message: "Select a text box first, then dictate".into(),
                });
                return false;
            }
            if let Err(error) = self
                .platform
                .paste(text, category.paste_keys(os), restore_delay_ms(target, os))
            {
                self.platform.show(Bar::Card {
                    text: shown,
                    message: error,
                });
                return false;
            }
        }
        if press_enter {
            self.platform.press_enter();
        }
        true
    }
}
