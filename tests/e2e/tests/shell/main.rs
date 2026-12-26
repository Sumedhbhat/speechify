use serde_json::json;
use speechify_harness::{Backend, Seed};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

fn main() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("shell-{}", std::process::id()));
    Backend::serve(&Seed::default(), &folder, |backend| {
        let passed = catch_unwind(AssertUnwindSafe(|| {
            each_window_may_only_call_its_own_commands(&backend);
        }))
        .is_ok();
        println!(
            "each window may only call its own commands: {}",
            if passed { "ok" } else { "FAILED" }
        );
        std::process::exit(i32::from(!passed));
    })
    .unwrap();
}

fn each_window_may_only_call_its_own_commands(backend: &Backend) {
    let listen = json!({"event": "speechify://event", "target": {"kind": "Any"}, "handler": 7});
    for window in ["main", "bar"] {
        assert!(
            backend.invoke(window, "plugin:event|listen", listen.clone()).is_ok(),
            "{window} may listen"
        );
        assert!(
            backend.invoke(window, "replay", json!({})).is_ok(),
            "{window} may catch up"
        );
    }
    assert_eq!(backend.invoke("main", "history", json!({})), Ok(json!([])));
    for command in [
        "history",
        "settings",
        "vocabulary",
        "set_settings",
        "plugin:app|version",
        "releases",
        "download_update",
        "install_update",
    ] {
        let refused = backend.invoke("bar", command, json!({})).unwrap_err();
        assert!(
            refused.as_str().is_some_and(|error| error.contains("not allowed")),
            "{command}: {refused}"
        );
    }
    for window in ["main", "bar"] {
        let refused = backend.invoke(window, "plugin:updater|check", json!({})).unwrap_err();
        assert!(
            refused.as_str().is_some_and(|error| error.contains("not allowed")),
            "{window} may not check for updates through the plugin: {refused}"
        );
    }
}
