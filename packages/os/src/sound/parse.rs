pub(super) fn parse_boolean(value: &str) -> Option<bool> {
    match value.trim() {
        "true" | "yes" => Some(true),
        "false" | "no" => Some(false),
        _ => None,
    }
}
