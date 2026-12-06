use speechify_core::context::Target;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Editable,
    NotEditable,
    Unknown,
}

pub trait FocusedApp {
    fn target(&mut self) -> Target;
    fn focus(&mut self) -> Focus;
    fn selection(&mut self) -> String;
}
