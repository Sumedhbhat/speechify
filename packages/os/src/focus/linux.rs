use super::Editable;

pub fn editable() -> Editable {
    // A failed window lookup also covers unavailable WM metadata; it
    // does not prove that the focused control cannot accept a paste.
    Editable::Unknown
}
