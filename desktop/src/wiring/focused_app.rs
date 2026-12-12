use super::Desktop;
use crate::diagnostics;
use speechify_application::services::{Focus, FocusedApp};
use speechify_core::context::Target;
use speechify_os::{focus, typing};

impl FocusedApp for Desktop {
    fn target(&mut self) -> Target {
        diagnostics::trace_duration("focus.target", focus::active_window)
            .map(|window| Target {
                app: window.app,
                process: window.process,
                title: window.title,
            })
            .unwrap_or_default()
    }

    fn focus(&mut self) -> Focus {
        match diagnostics::trace_duration("focus.editable", focus::editable) {
            focus::Editable::Yes => Focus::Editable,
            focus::Editable::No => Focus::NotEditable,
            focus::Editable::Unknown => Focus::Unknown,
        }
    }

    fn selection(&mut self) -> String {
        diagnostics::trace_duration("typing.selection", typing::selection)
    }
}
