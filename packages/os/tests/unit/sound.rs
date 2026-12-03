use super::*;

#[test]
fn mute_queries_preserve_muted_and_unmuted_states() {
    assert_eq!(parse_boolean("true\n"), Some(true));
    assert_eq!(parse_boolean("false"), Some(false));
    assert_eq!(parse_boolean(" yes"), Some(true));
    assert_eq!(parse_boolean("no"), Some(false));
    assert_eq!(parse_boolean(""), None);
    assert_eq!(parse_boolean("error"), None);
    assert_eq!(pipewire_muted("Volume: 0.30 [MUTED]\n"), Some(true));
    assert_eq!(pipewire_muted("Volume: 1.00\n"), Some(false));
    assert_eq!(pipewire_muted("Volume: error"), None);
    assert_eq!(pipewire_muted("Volume: 1.0 unexpected"), None);
    assert_eq!(pipewire_muted("error"), None);
}
