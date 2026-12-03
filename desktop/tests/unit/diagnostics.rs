use super::*;

#[test]
fn crash_export_skips_rejected_newer_reports_and_keeps_three_readable_ones() {
    let dir = std::env::temp_dir().join(format!("speechify-crash-selection-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for pid in 1..=4 {
        let report = serde_json::json!({"pid": pid, "threads": []});
        std::fs::write(dir.join(format!("speechify-0{pid}.ips")), format!("{{}}\n{report}")).unwrap();
    }
    std::fs::write(dir.join("speechify-90.ips"), "malformed").unwrap();
    std::fs::write(dir.join("speechify-91.ips"), vec![b'x'; (2 * LIMIT + 1) as usize]).unwrap();
    std::fs::create_dir(dir.join("speechify-92.ips")).unwrap();
    let summaries = crash_summaries(Some(&dir));
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(
        summaries
            .iter()
            .map(|summary| summary["pid"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![4, 3, 2]
    );
}

#[test]
fn support_export_is_bounded_and_excludes_private_files_and_crash_fields() {
    let dir = std::env::temp_dir().join(format!("speechify-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("diagnostics.log"), "typing.paste begin\n").unwrap();
    std::fs::write(dir.join("speechify.db"), "private transcript and key").unwrap();
    let raw = serde_json::json!({
        "captureTime": "2026-11-17", "pid": 42,
        "exception": {"signal": "SIGTRAP", "type": "EXC_BREAKPOINT"},
        "userID": "private-user", "procPath": "/Users/private-path", "asi": "private-message",
        "usedImages": [{"name": "HIToolbox", "path": "/private/library/path"}],
        "threads": [{"triggered": true, "threadState": "private-registers",
            "frames": [{"symbol": "TSMGetInputSourceProperty", "imageIndex": 0, "imageOffset": 10}]}],
    });
    std::fs::write(dir.join("speechify-test.ips"), format!("{{}}\n{raw}")).unwrap();
    let path = export(&dir, &dir, "test-version", Some(&dir)).unwrap();
    let contents = std::fs::read_to_string(&path).unwrap();
    let bundle: serde_json::Value = serde_json::from_str(&contents).unwrap();
    assert_eq!(bundle["app_version"], "test-version");
    assert_eq!(bundle["logs"]["diagnostics.previous.log"]["status"], "missing");
    assert_eq!(bundle["logs"]["diagnostics.log"]["content"], "typing.paste begin\n");
    assert_eq!(
        bundle["native_crashes"][0]["frames"][0]["symbol"],
        "TSMGetInputSourceProperty"
    );
    assert!(!contents.contains("private"));
    std::fs::write(dir.join("diagnostics.previous.log"), vec![b'x'; LIMIT as usize + 100]).unwrap();
    let bounded = read_log(&dir.join("diagnostics.previous.log"));
    assert_eq!(bounded["status"], "truncated");
    assert_eq!(bounded["content"].as_str().unwrap().len(), LIMIT as usize);
    assert_eq!(read_log(&dir)["status"], "unreadable");
    assert!(export(&dir, &dir.join("nonexistent"), "test", None).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn panic_hook_does_not_relock_logger() {
    const CHILD_DIR: &str = "SPEECHIFY_PANIC_TEST_CHILD";
    if let Some(dir) = std::env::var_os(CHILD_DIR) {
        init(Path::new(&dir)).unwrap();
        let _guard = LOG.get().unwrap().lock().unwrap();
        panic!("private panic payload");
    }
    let dir = std::env::temp_dir().join(format!("speechify-panic-{}", std::process::id()));
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("panic_hook_does_not_relock_logger")
        .env(CHILD_DIR, &dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("panic hook blocked behind logger mutex");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert!(!status.success());
    assert!(!std::fs::read_to_string(dir.join("diagnostics.log"))
        .unwrap()
        .contains("private panic payload"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn writes_are_visible_before_close_and_rotation_keeps_one_previous_file() {
    let dir = std::env::temp_dir().join(format!("speechify-diagnostics-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("diagnostics.log");
    let mut log = Log::new(path.clone()).unwrap();
    log.write("capture begin\n").unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().ends_with("capture begin\n"));
    log.write(&"x".repeat(LIMIT as usize - 14)).unwrap();
    log.write("paste begin\n").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "paste begin\n");
    log.write(&"y".repeat(LIMIT as usize - 12)).unwrap();
    log.write("restart\n").unwrap();
    assert!(std::fs::read_to_string(path.with_extension("previous.log"))
        .unwrap()
        .starts_with("paste begin\n"));
    drop(log);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn last_begin_survives_exit_without_destructors() {
    const CHILD_DIR: &str = "SPEECHIFY_DIAGNOSTICS_TEST_CHILD";
    if let Some(dir) = std::env::var_os(CHILD_DIR) {
        init(Path::new(&dir)).unwrap();
        trace_duration("typing.paste", || std::process::exit(23));
        unreachable!();
    }
    let dir = std::env::temp_dir().join(format!("speechify-diagnostics-exit-{}", std::process::id()));
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("last_begin_survives_exit_without_destructors")
        .env(CHILD_DIR, &dir)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(23));
    let contents = std::fs::read_to_string(dir.join("diagnostics.log")).unwrap();
    assert!(contents.contains("stage=typing.paste begin"));
    assert!(!contents.contains("stage=typing.paste end"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn instrumentation_preserves_values_and_errors() {
    let dir = std::env::temp_dir().join(format!("speechify-diagnostics-events-{}", std::process::id()));
    init(&dir).unwrap();
    assert_eq!(trace_duration("test", || 7), 7);
    assert_eq!(trace_result("test", || Ok::<_, &str>(42)), Ok(42));
    assert_eq!(
        trace_result("test", || Err::<(), _>("private error")),
        Err("private error")
    );
    let contents = std::fs::read_to_string(dir.join("diagnostics.log")).unwrap();
    assert!(contents.contains("stage=test begin"));
    assert!(contents.contains("stage=test ok"));
    assert!(contents.contains("stage=test error"));
    assert!(contents.contains("stage=test end elapsed_ms="));
    assert!(!contents.contains("private error"));
    // The process-global logger owns the file until process exit.
    #[cfg(unix)]
    std::fs::remove_dir_all(dir).unwrap();
}
