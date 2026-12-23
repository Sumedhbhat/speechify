use serde_json::json;
use speechify_harness::{Backend, Seed};
use std::path::PathBuf;

#[test]
fn each_window_may_only_call_its_own_commands() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("shell");
    let backend = Backend::start(&Seed::default(), &folder).unwrap();
    assert_eq!(backend.invoke("main", "history", json!({})), Ok(json!([])));
    assert!(backend.invoke("bar", "replay", json!({})).is_ok());
    for command in ["history", "settings", "vocabulary"] {
        let refused = backend.invoke("bar", command, json!({})).unwrap_err();
        assert!(
            refused.as_str().is_some_and(|error| error.contains(command)),
            "{refused}"
        );
    }
}
