#[cfg(target_os = "linux")]
mod support;

#[cfg(target_os = "linux")]
mod linux {
    use crate::support::desk::{self, Copier, Listener};
    use crate::support::panel::Panel;
    use crate::support::*;
    use serde_json::{json, Value};
    use speechify_core::catalog;
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Manager};

    type Scenario = (&'static str, fn(&World));

    pub static QUIT_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    extern "C" fn quit_was_requested() {
        if !QUIT_REQUESTED.load(std::sync::atomic::Ordering::SeqCst) {
            eprintln!("Speechify exited before the scenarios asked it to quit");
            std::process::abort();
        }
    }

    extern "C" {
        fn atexit(callback: extern "C" fn()) -> std::ffi::c_int;
    }

    pub fn require_requested_quit() {
        assert_eq!(unsafe { atexit(quit_was_requested) }, 0);
    }

    pub struct World {
        pub app: AppHandle,
        pub server: Server,
        pub panel: Panel,
        pub events: Events,
        pub target: App,
    }

    fn install(source: &str, model: &catalog::Model) {
        let source =
            std::env::var(source).unwrap_or_else(|_| panic!("{source} is needed: run scripts/fetch-test-fixtures.sh"));
        let dir = data_dir().join("models");
        std::fs::create_dir_all(&dir).unwrap();
        let path = catalog::path(&dir, model);
        std::fs::copy(source, &path).unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(model.bytes)
            .unwrap();
    }

    fn feed(version: &str) -> Value {
        json!({
            "version": version,
            "notes": "Faster dictation",
            "pub_date": "2026-12-01T00:00:00Z",
            "platforms": {
                format!("linux-{}", std::env::consts::ARCH): {"url": "http://127.0.0.1:9/update.AppImage", "signature": "dW50cnVzdGVk"},
            },
        })
    }

    pub fn prepare() -> (Server, Panel, tauri::Context) {
        private_session();
        let server = Server::start();
        server.on(
            "POST /v1/audio/transcriptions",
            Reply::json(json!({"text": "hello from the server"})),
        );
        server.on(
            "GET /api/tags",
            Reply::json(json!({"models": [{"name": "qwen3:1.7b"}, {"name": "qwen3.5:9b-q4_K_M"}]})),
        );
        server.on(
            "POST /api/chat",
            Reply::json(json!({"message": {"role": "assistant", "content": "Hello from the server."}, "done": true})),
        );
        server.on("POST /api/generate", Reply::json(json!({"done": true})));
        server.on(
            "POST /api/pull",
            Reply::text(
                200,
                "{\"status\":\"pulling\",\"total\":10,\"completed\":5}\n{\"status\":\"success\",\"total\":10,\"completed\":10}\n",
            ),
        );
        server.on("GET /feed.json", Reply::json(feed("0.0.1")));
        server.on("CONNECT", Reply::text(502, "").after(Duration::from_millis(1500)));
        std::env::set_var("HTTPS_PROXY", server.url(""));
        std::fs::create_dir_all(log_dir().join("diagnostics.previous.log")).unwrap();
        std::fs::write(log_dir().join("diagnostics.log"), "x".repeat(1024 * 1024 - 200) + "\n").unwrap();
        let panel = Panel::start();
        install("SPEECHIFY_TEST_STREAM_MODEL", &catalog::dictation());
        install("SPEECHIFY_TEST_MODEL", &catalog::teacher());
        let mut context = speechify_desktop::context();
        context.set_default_window_icon(None);
        context.config_mut().plugins.0.insert(
            "updater".into(),
            json!({
                "pubkey": "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDczNDY5OEE2ODBDODkyRTUKUldUbGtzaUFwcGhHYzFVY3c2V1FvM3NoZnhqYXlOMTdoVTVlbzZ4c1lqQ1dGbXNPb0J5N1JvT3cK",
                "endpoints": [server.url("/feed.json")],
                "dangerousInsecureTransportProtocol": true,
            }),
        );
        (server, panel, context)
    }

    fn settings(world: &World, change: impl FnOnce(&mut Value)) {
        let mut settings = call(&world.app, "get_settings", json!({}));
        change(&mut settings);
        call(&world.app, "save_settings", json!({ "settings": settings }));
        std::thread::sleep(Duration::from_millis(200));
    }

    fn hold(world: &World, keys: &[&str], speech: &[i16]) {
        world.target.focus();
        for key in keys {
            world.target.press(key);
        }
        world.events.bar("listening");
        desk::say(speech).wait().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        for key in keys.iter().rev() {
            world.target.release(key);
        }
    }

    fn pasted(world: &World) -> String {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(text) = world
                .target
                .seen()
                .iter()
                .find_map(|seen| seen.strip_prefix("pasted:").map(String::from))
            {
                return text;
            }
            assert!(
                Instant::now() < deadline,
                "nothing was pasted; bar: {:?}",
                world.events.all("bar")
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn fresh(world: &World) {
        world.events.clear();
        world.target.calm();
        world.target.react("v", || {
            Some(format!("pasted:{}", desk::clipboard_text().unwrap_or_default()))
        });
    }

    fn history(world: &World) -> Vec<Value> {
        call(&world.app, "history", json!({"search": "", "limit": 50, "offset": 0}))
            .as_array()
            .unwrap()
            .clone()
    }

    fn diagnostics() -> String {
        let previous = std::fs::read_to_string(log_dir().join("diagnostics.previous.log")).unwrap_or_default();
        previous + &std::fs::read_to_string(log_dir().join("diagnostics.log")).unwrap_or_default()
    }

    fn a_full_log_rotates_once_its_old_copy_can_go(world: &World) {
        let previous = log_dir().join("diagnostics.previous.log");
        eventually("the windows", || world.app.get_webview_window("main").is_some());
        assert!(previous.is_dir());
        std::fs::remove_dir(&previous).unwrap();
        call(&world.app, "check_update", json!({}));
        eventually("the log to rotate", || previous.is_file());
        let current = std::fs::metadata(log_dir().join("diagnostics.log")).unwrap().len();
        assert!(current < 4096, "{current}");
        assert!(std::fs::read_to_string(log_dir().join("diagnostics.log"))
            .unwrap()
            .contains("stage=update.check"));
    }

    fn a_panic_is_logged_without_its_message(_: &World) {
        let crash = std::thread::spawn(|| panic!("the private words someone dictated"));
        assert!(crash.join().is_err());
        let log = diagnostics();
        assert!(log.contains("stage=panic app.rs:"));
        assert!(!log.contains("private words"));
    }

    fn terminals_get_shift_paste_and_enter(world: &World) {
        call(
            &world.app,
            "save_rules",
            json!({"rules": [{"pattern": "Notepad", "category": "terminal"}]}),
        );
        settings(world, |settings| settings["press_enter"] = json!(true));
        world.server.on(
            "POST /v1/audio/transcriptions",
            Reply::json(json!({"text": "hello from the server press enter"})),
        );
        fresh(world);
        hold(world, &["Shift_R"], &desk::tone(0.5, 0.5));
        world.target.wait_until_seen("-Return");
        let seen = world.target.seen();
        let paste = seen.iter().position(|key| key == "+v").unwrap();
        assert_eq!(
            seen[paste - 2..paste],
            ["+Control_L".to_string(), "+Shift_L".to_string()]
        );
        assert!(seen[paste..].contains(&"+Return".to_string()));
        call(&world.app, "save_rules", json!({"rules": []}));
        settings(world, |settings| settings["press_enter"] = json!(false));
        world.server.on(
            "POST /v1/audio/transcriptions",
            Reply::json(json!({"text": "hello from the server"})),
        );
    }

    fn a_local_model_cleans_up_while_listening(world: &World) {
        let models = call(&world.app, "models", json!({}));
        let active = models
            .as_array()
            .unwrap()
            .iter()
            .find(|model| model["active"] == true)
            .unwrap()["id"]
            .clone();
        call(&world.app, "delete_model", json!({ "id": active }));
        settings(world, |settings| settings["speech"]["remote_url"] = json!(""));
        eventually("the missing model to be reported", || {
            call(&world.app, "get_status", json!({}))["speech_error"]
                .as_str()
                .is_some_and(|error| error.contains("is not downloaded yet"))
        });
        install("SPEECHIFY_TEST_MODEL", &catalog::dictation());
        settings(world, |_| {});
        eventually("the speech model", || {
            call(&world.app, "get_status", json!({}))["speech_ready"] == true
        });
        fresh(world);
        let asked = world.server.requests("POST /api/chat").len();
        let mut twice = desk::speech();
        twice.extend(vec![0; 16_000]);
        twice.extend(desk::speech());
        twice.extend(vec![0; 48_000]);
        hold(world, &["Shift_R"], &twice);
        assert!(pasted(world).to_lowercase().contains("country"));
        assert!(world.server.requests("POST /api/chat").len() > asked);
        assert!(diagnostics().contains("stage=speech.detect ok"));
        settings(world, |settings| {
            settings["speech"]["remote_url"] = json!(world.server.url("/v1"))
        });
    }

    fn starts_quietly_in_the_tray(world: &World) {
        eventually("the windows", || world.app.get_webview_window("bar").is_some());
        let main = world.app.get_webview_window("main").unwrap();
        assert!(!main.is_visible().unwrap());
        let bar = world.app.get_webview_window("bar").unwrap();
        eventually("the bar", || bar.is_visible().unwrap_or(false));
        eventually("the speech model", || {
            call(&world.app, "get_status", json!({}))["speech_ready"] == true
        });
        let status = call(&world.app, "get_status", json!({}));
        assert_eq!(status["platform"], "linux");
        assert_eq!(status["wayland"], false);
        assert_eq!(status["shortcuts"], true);
        assert_eq!(status["updates"], false);
        assert_eq!(status["speech_error"], "");
        assert!(status["microphones"]
            .as_array()
            .unwrap()
            .contains(&json!("Test microphone")));
        let entries = world.panel.entries();
        for label in [
            "Open Speechify",
            "Start or stop dictation",
            "Paste last dictation",
            "Copy last dictation",
            "Settings",
            "Quit Speechify",
        ] {
            assert!(entries.contains_key(label), "{label}: {entries:?}");
        }
    }

    fn speech_is_typed_into_the_focused_app(world: &World) {
        settings(world, |settings| {
            settings["sounds"] = json!(true);
            settings["mute_while_dictating"] = json!(true);
            settings["keep_audio"] = json!(true);
            settings["rewrite"]["enabled"] = json!(false);
        });
        fresh(world);
        let speaker = Listener::speaker();
        hold(world, &["Shift_R"], &desk::speech());
        let text = pasted(world);
        assert!(text.to_lowercase().contains("country"), "{text}");
        world.events.bar("done");
        world.events.wait("history-changed", |_| true);
        assert!(!world.events.all("level").is_empty());
        assert!(speaker.peak() > 0);
        assert_eq!(
            wpctl_calls(),
            vec!["set-mute @DEFAULT_AUDIO_SINK@ 1", "set-mute @DEFAULT_AUDIO_SINK@ 0"]
        );
        let last = history(world)[0].clone();
        assert_eq!(last["app"], "Notepad");
        assert_eq!(std::fs::read_dir(data_dir().join("audio")).unwrap().count(), 1);
        let log = diagnostics();
        for stage in [
            "capture.start ok",
            "typing.paste ok",
            "focus.target",
            "focus.editable",
            "speech.stream_feed",
        ] {
            assert!(log.contains(&format!("stage={stage}")), "{stage}");
        }
    }

    fn history_can_be_read_corrected_and_exported(world: &World) {
        let id = history(world)[0]["id"].as_i64().unwrap();
        let replacements = call(
            &world.app,
            "edit_dictation",
            json!({"id": id, "text": "Ask not what your nation can do for you."}),
        );
        assert!(replacements.is_array());
        call(&world.app, "flag_dictation", json!({"id": id, "flagged": true}));
        let audio = call(&world.app, "dictation_audio", json!({"id": id}));
        assert!(audio.as_str().unwrap().starts_with("data:audio/wav;base64,UklGR"));
        assert!(call(&world.app, "get_insights", json!({})).is_object());
        assert!(refuse(&world.app, "export_training", json!({})).starts_with("Nothing to export yet"));
        let found = call(
            &world.app,
            "history",
            json!({"search": "country", "limit": 10, "offset": 0}),
        );
        assert_eq!(found.as_array().unwrap().len(), 1);
        assert!(call(
            &world.app,
            "try_format",
            json!({"text": "hello there", "app": "Notepad"})
        )
        .is_string());
        assert!(refuse(&world.app, "try_format", json!({"text": "hello there"})).contains("app"));
        assert!(refuse(&world.app, "dictation_audio", json!({"id": "first"})).contains("id"));
        assert!(refuse(&world.app, "pull_rewrite_model", json!({})).contains("model"));
        call(&world.app, "copy_text", json!({"text": "copied from the history page"}));
        assert_eq!(desk::clipboard_text().as_deref(), Some("copied from the history page"));
    }

    fn vocabulary_snippets_notes_and_rules_are_kept(world: &World) {
        call(
            &world.app,
            "add_word",
            json!({"heard": "speech ify", "term": "Speechify"}),
        );
        let words = call(&world.app, "dictionary", json!({}));
        let word = words
            .as_array()
            .unwrap()
            .iter()
            .find(|word| word["term"] == "Speechify")
            .unwrap()
            .clone();
        call(&world.app, "remove_word", json!({"id": word["id"]}));
        let suggestions = call(&world.app, "suggestions", json!({}));
        let id = suggestions
            .as_array()
            .unwrap()
            .first()
            .map_or(json!(999), |suggestion| suggestion["id"].clone());
        let _ = invoke(&world.app, "resolve_suggestion", json!({"id": id, "accept": false}));
        let snippet = call(
            &world.app,
            "save_snippet",
            json!({"id": null, "trigger": "my address", "expansion": "1 Main Street"}),
        );
        assert_eq!(call(&world.app, "snippets", json!({})).as_array().unwrap().len(), 1);
        call(&world.app, "delete_snippet", json!({"id": snippet}));
        let note = call(
            &world.app,
            "save_note",
            json!({"id": null, "title": "Groceries", "body": "milk"}),
        );
        assert_eq!(call(&world.app, "notes", json!({}))[0]["title"], "Groceries");
        call(&world.app, "delete_note", json!({"id": note}));
        let rules = json!([{"pattern": "Notepad", "category": "personal"}]);
        call(&world.app, "save_rules", json!({ "rules": rules }));
        assert_eq!(call(&world.app, "rules", json!({})), rules);
        call(&world.app, "save_rules", json!({"rules": []}));
    }

    fn a_speech_server_and_cleanup_model_can_be_used(world: &World) {
        settings(world, |settings| {
            settings["speech"]["remote_url"] = json!(world.server.url("/v1"));
            settings["rewrite"]["enabled"] = json!(true);
            settings["rewrite"]["url"] = json!(world.server.url(""));
            settings["rewrite"]["min_words"] = json!(1);
            settings["mute_while_dictating"] = json!(false);
        });
        assert_eq!(call(&world.app, "rewrite_status", json!({}))["reachable"], true);
        fresh(world);
        hold(world, &["Shift_R"], &desk::tone(1.0, 0.5));
        assert_eq!(pasted(world), "Hello from the server. ");
        world.events.bar("done");
        assert!(!world.server.requests("POST /v1/audio/transcriptions").is_empty());
        assert!(!world.server.requests("POST /api/chat").is_empty());
        eventually("the cleanup model to be warmed", || {
            !world.server.requests("POST /api/generate").is_empty()
        });
        let log = diagnostics();
        assert!(log.contains("stage=speech.detect unavailable"));
        assert!(log.contains("stage=rewrite ok"));
    }

    fn command_mode_rewrites_the_selection(world: &World) {
        fresh(world);
        let copier = std::sync::Arc::new(std::sync::Mutex::new(Copier::new()));
        let selecting = copier.clone();
        world.target.react("c", move || {
            selecting.lock().unwrap().copy("the selected words");
            None
        });
        hold(world, &["Control_L", "Super_L", "Alt_L"], &desk::tone(1.0, 0.5));
        assert_eq!(pasted(world), "Hello from the server.");
        world.events.bar("done");
        assert!(world.target.seen().contains(&"+c".to_string()));
        let chat = world.server.requests("POST /api/chat");
        assert!(String::from_utf8_lossy(chat.last().unwrap()).contains("the selected words"));
    }

    fn the_tray_pastes_copies_and_opens_pages(world: &World) {
        fresh(world);
        world.target.focus();
        world.panel.click("Paste last dictation");
        assert_eq!(pasted(world).trim_end(), "Hello from the server.");
        world.panel.click("Copy last dictation");
        world
            .events
            .wait("bar", |bar| bar["message"] == "Copied your last dictation");
        assert_eq!(desk::clipboard_text().as_deref(), Some("Hello from the server."));
        world.panel.click("Open Speechify");
        world.events.wait("navigate", |page| page == "home");
        let main = world.app.get_webview_window("main").unwrap();
        eventually("the main window", || main.is_visible().unwrap());
        main.close().unwrap();
        eventually("the main window to hide", || !main.is_visible().unwrap());
        assert!(world.app.get_webview_window("main").is_some());
        world.panel.click("Settings");
        world.events.wait("navigate", |page| page == "settings");
        main.hide().unwrap();
    }

    fn the_bar_can_start_cancel_retry_and_dismiss(world: &World) {
        fresh(world);
        world.target.focus();
        call(&world.app, "bar_action", json!({"action": "click"}));
        world.events.bar("listening");
        desk::say(&desk::tone(0.5, 0.5)).wait().unwrap();
        call(&world.app, "bar_action", json!({"action": "cancel"}));
        world.events.wait("bar", |bar| {
            bar["message"] == "Dictation cancelled" && bar["undo"] == true
        });
        call(&world.app, "bar_action", json!({"action": "undo"}));
        assert_eq!(pasted(world).trim_end(), "Hello from the server.");
        call(&world.app, "bar_action", json!({"action": "dismiss"}));
        world.events.wait("bar", |bar| bar["state"] == "idle");
        call(&world.app, "bar_hit", json!({"rects": [[0.0, 0.0, 220.0, 48.0]]}));
        let bar = world.app.get_webview_window("bar").unwrap();
        let position = bar.outer_position().unwrap();
        world
            .target
            .move_pointer(position.x as i16 + 20, position.y as i16 + 20);
        world.events.wait("bar-hover", |hover| hover == true);
        world.target.move_pointer(5, 5);
        world.events.wait("bar-hover", |hover| hover == false);
    }

    fn paused_shortcuts_belong_to_the_shortcut_recorder(world: &World) {
        fresh(world);
        call(&world.app, "pause_shortcuts", json!({"paused": true}));
        world.target.press("Shift_R");
        std::thread::sleep(Duration::from_millis(800));
        call(&world.app, "pause_shortcuts", json!({"paused": false}));
        std::thread::sleep(Duration::from_millis(300));
        world.target.release("Shift_R");
        std::thread::sleep(Duration::from_millis(300));
        assert!(world.events.all("bar").iter().all(|bar| bar["state"] != "listening"));
    }

    fn saving_settings_lets_go_of_a_held_shortcut(world: &World) {
        fresh(world);
        world.target.focus();
        world.target.press("Shift_R");
        world.events.bar("listening");
        desk::say(&desk::tone(0.5, 0.5)).wait().unwrap();
        settings(world, |_| {});
        world.target.release("Shift_R");
        assert_eq!(pasted(world).trim_end(), "Hello from the server.");
        world.events.bar("done");
    }

    fn a_second_launch_controls_the_running_app(world: &World) {
        fresh(world);
        let launch = |arguments: &[&str]| {
            let status = Command::new(env!("CARGO_BIN_EXE_speechify"))
                .args(arguments)
                .status()
                .unwrap();
            assert!(status.success(), "{arguments:?}");
        };
        world.target.focus();
        launch(&["--toggle"]);
        world.events.bar("listening");
        launch(&["--cancel"]);
        world.events.wait("bar", |bar| bar["message"] == "Dictation cancelled");
        launch(&["--background"]);
        let checks = diagnostics().matches("stage=update.check current").count();
        launch(&["--update"]);
        eventually("the update check", || {
            diagnostics().matches("stage=update.check current").count() > checks
        });
        launch(&[]);
        world.events.wait("navigate", |page| page == "home");
        world.app.get_webview_window("main").unwrap().hide().unwrap();
    }

    fn updates_are_checked_against_the_feed(world: &World) {
        assert_eq!(call(&world.app, "check_update", json!({})), Value::Null);
        world.server.on("GET /feed.json", Reply::json(feed("99.0.0")));
        assert_eq!(
            call(&world.app, "check_update", json!({})),
            json!({"version": "99.0.0", "notes": "Faster dictation"})
        );
        let error = refuse(&world.app, "install_update", json!({}));
        assert!(error.starts_with("Could not install the update"), "{error}");
        world.server.on(
            "GET /feed.json",
            Reply::json(feed("99.0.0")).after(Duration::from_millis(800)),
        );
        let app = world.app.clone();
        let first = std::thread::spawn(move || invoke(&app, "install_update", json!({})));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            refuse(&world.app, "install_update", json!({})),
            "An update is already installing."
        );
        assert!(first.join().unwrap().is_err());
        world
            .server
            .on("GET /feed.json", Reply::text(500, "{\"error\": \"down\"}"));
        assert!(refuse(&world.app, "check_update", json!({})).starts_with("Could not check for updates"));
        world.server.on("GET /feed.json", Reply::json(feed("0.0.1")));
        assert_eq!(
            refuse(&world.app, "install_update", json!({})),
            "Speechify is already up to date."
        );
    }

    fn models_can_be_listed_fetched_and_removed(world: &World) {
        let models = call(&world.app, "models", json!({}));
        let models = models.as_array().unwrap();
        assert!(models
            .iter()
            .any(|model| model["active"] == true && model["installed"] == true));
        let missing = models.iter().find(|model| model["teacher"] == true).unwrap()["id"].clone();
        call(&world.app, "delete_model", json!({ "id": missing }));
        let models = call(&world.app, "models", json!({}));
        assert!(models
            .as_array()
            .unwrap()
            .iter()
            .any(|model| model["id"] == missing && model["installed"] == false));
        world.events.clear();
        call(&world.app, "download_model", json!({ "id": missing }));
        call(&world.app, "download_model", json!({ "id": missing }));
        call(&world.app, "cancel_download", json!({ "id": missing }));
        world
            .events
            .wait("model-progress", |progress| progress["id"] == missing);
        call(&world.app, "run_teacher", json!({}));
        let failed = world.events.wait("teacher-finished", |_| true);
        assert!(failed["report"].is_null());
        assert!(failed["error"].as_str().unwrap().contains("is not downloaded yet"));
        install("SPEECHIFY_TEST_MODEL", &catalog::teacher());
        assert!(!refuse(&world.app, "download_model", json!({"id": "no-such-model"})).is_empty());
        call(&world.app, "pull_rewrite_model", json!({"model": "qwen3:1.7b"}));
        world
            .events
            .wait("rewrite-progress", |progress| progress["finished"] == true);
    }

    fn the_nightly_review_runs_on_request(world: &World) {
        world.events.clear();
        call(&world.app, "run_teacher", json!({}));
        let finished = world.events.wait("teacher-finished", |_| true);
        assert_eq!(finished["error"], "", "{finished}");
        assert_eq!(call(&world.app, "teacher_status", json!({}))["running"], false);
        let training = call(&world.app, "export_training", json!({}));
        assert!(std::path::Path::new(training.as_str().unwrap()).exists());
        fresh(world);
        world.target.focus();
        world.target.press("Shift_R");
        world.events.bar("listening");
        call(&world.app, "run_teacher", json!({}));
        world.events.wait("teacher-finished", |payload| {
            payload["error"] == "Finish dictating first, then try again."
        });
        world.target.release("Shift_R");
        world
            .events
            .wait("bar", |bar| bar["state"] != "listening" && bar["state"] != "processing");
    }

    fn a_busy_worker_drops_shortcuts_pressed_meanwhile(world: &World) {
        fresh(world);
        world.server.on(
            "POST /v1/audio/transcriptions",
            Reply::json(json!({"text": "hello from the server"})).after(Duration::from_millis(1500)),
        );
        hold(world, &["Shift_R"], &desk::tone(0.5, 0.5));
        world.events.bar("processing");
        world.target.press("Alt_L");
        world.target.press("Shift_L");
        world.target.press("z");
        world.target.release("z");
        world.target.release("Shift_L");
        world.target.release("Alt_L");
        call(&world.app, "run_teacher", json!({}));
        world.panel.click("Start or stop dictation");
        world.events.wait("bar", |bar| {
            bar["message"] == "Speechify was busy. Try the shortcut again."
        });
        world.events.wait("teacher-finished", |payload| {
            payload["error"] == "Finish dictating first, then try again."
        });
        world.server.on(
            "POST /v1/audio/transcriptions",
            Reply::json(json!({"text": "hello from the server"})),
        );
    }

    fn failures_are_shown_on_the_bar(world: &World) {
        fresh(world);
        world.server.on(
            "POST /v1/audio/transcriptions",
            Reply::text(500, "{\"error\": \"overloaded\"}"),
        );
        hold(world, &["Shift_R"], &desk::tone(0.5, 0.5));
        world
            .events
            .wait("bar", |bar| bar["error"] == true && bar["undo"] == true);
        world.server.on(
            "POST /v1/audio/transcriptions",
            Reply::json(json!({"text": "hello from the server"})),
        );
        settings(world, |settings| settings["microphone"] = json!("Unplugged microphone"));
        fresh(world);
        world.target.focus();
        world.target.press("Shift_R");
        world.events.wait("bar", |bar| {
            bar["error"] == true
                && bar["message"]
                    .as_str()
                    .is_some_and(|message| message.starts_with("The microphone could not"))
        });
        world.target.release("Shift_R");
        settings(world, |settings| settings["microphone"] = json!(""));
        fresh(world);
        let mut shell = Command::new("sleep").arg("30").spawn().unwrap();
        let other = App::open("Terminal", "Shell");
        other.belong_to(shell.id());
        world.target.focus();
        world.target.press("Shift_R");
        world.events.bar("listening");
        desk::say(&desk::tone(0.5, 0.5)).wait().unwrap();
        other.focus();
        world.target.release("Shift_R");
        world.events.wait("bar", |bar| bar["state"] == "card");
        drop(other);
        shell.kill().unwrap();
        shell.wait().unwrap();
    }

    fn settings_change_what_the_desktop_does(world: &World) {
        settings(world, |settings| settings["launch_at_login"] = json!(true));
        assert!(autostart_file().exists());
        settings(world, |settings| settings["launch_at_login"] = json!(false));
        assert!(!autostart_file().exists());
        let autostart = autostart_file().parent().unwrap().to_path_buf();
        std::fs::remove_dir_all(&autostart).unwrap();
        std::fs::write(&autostart, "not a folder").unwrap();
        let mut current = call(&world.app, "get_settings", json!({}));
        current["launch_at_login"] = json!(true);
        let error = refuse(&world.app, "save_settings", json!({ "settings": current }));
        assert!(error.starts_with("Could not update launch at login"), "{error}");
        std::fs::remove_file(&autostart).unwrap();
        settings(world, |settings| settings["show_bar_always"] = json!(false));
        let bar = world.app.get_webview_window("bar").unwrap();
        eventually("the bar to hide", || !bar.is_visible().unwrap());
        settings(world, |settings| settings["show_bar_always"] = json!(true));
        eventually("the bar to show", || bar.is_visible().unwrap());
    }

    fn diagnostics_can_be_exported(world: &World) {
        let path = PathBuf::from(call(&world.app, "export_diagnostics", json!({})).as_str().unwrap());
        assert!(path.starts_with(downloads_dir()));
        let bundle: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(bundle["platform"], "linux");
        assert_eq!(bundle["native_crashes"], json!([]));
        assert!(bundle["logs"]["diagnostics.log"]["content"]
            .as_str()
            .unwrap()
            .contains("stage=update.check"));
        std::fs::remove_file(log_dir().join("diagnostics.previous.log")).unwrap();
        let path = PathBuf::from(call(&world.app, "export_diagnostics", json!({})).as_str().unwrap());
        let bundle: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(bundle["logs"]["diagnostics.previous.log"]["status"], "missing");
        std::fs::remove_dir_all(downloads_dir()).unwrap();
        assert_eq!(
            refuse(&world.app, "export_diagnostics", json!({})),
            "Could not save diagnostics. Check that your Downloads folder is writable."
        );
        std::fs::create_dir_all(downloads_dir()).unwrap();
        let dirs = scratch().join("config/user-dirs.dirs");
        std::fs::remove_file(&dirs).unwrap();
        assert_eq!(
            refuse(&world.app, "export_diagnostics", json!({})),
            "Could not find your Downloads folder."
        );
        std::fs::write(dirs, "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\n").unwrap();
    }

    fn forgetting_everything_clears_the_history(world: &World) {
        world.events.clear();
        assert!(!history(world).is_empty());
        settings(world, |settings| settings["retention"] = json!("never"));
        world.events.wait("history-changed", |_| true);
        assert!(history(world).is_empty());
        settings(world, |settings| settings["retention"] = json!("keep"));
        call(&world.app, "delete_dictations", json!({"ids": null}));
    }

    fn old_dictations_expire_while_idle(world: &World) {
        settings(world, |settings| settings["retention"] = json!("day"));
        world.events.clear();
        let store = speechify_core::store::Store::open(&data_dir().join("speechify.db")).unwrap();
        store
            .add_dictation(&speechify_core::store::Dictation {
                created_at: chrono_free_now() - 3 * 86_400,
                text: "An old note".into(),
                raw: "an old note".into(),
                app: "Notepad".into(),
                words: 3,
                ..Default::default()
            })
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(130);
        while world.events.all("history-changed").is_empty() {
            assert!(Instant::now() < deadline, "the old dictation was never removed");
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(history(world).is_empty());
    }

    fn chrono_free_now() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
    }

    fn quitting_while_a_dictation_is_processed(world: &World) {
        world.app.get_webview_window("bar").unwrap().destroy().unwrap();
        settings(world, |_| {});
        world.server.on(
            "POST /v1/audio/transcriptions",
            Reply::json(json!({"text": "hello from the server"})).after(Duration::from_millis(2000)),
        );
        world.app.get_webview_window("main").unwrap().destroy().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        fresh(world);
        hold(world, &["Shift_R"], &desk::tone(0.5, 0.5));
        world.events.bar("processing");
        QUIT_REQUESTED.store(true, std::sync::atomic::Ordering::SeqCst);
        world.panel.click("Quit Speechify");
        world
            .events
            .wait("bar", |bar| bar["message"] == "Speechify is quitting.");
        std::thread::sleep(Duration::from_secs(30));
        panic!("Speechify did not quit");
    }

    pub fn run(world: World) {
        let scenarios: &[Scenario] = &[
            (
                "a full log rotates once its old copy can go",
                a_full_log_rotates_once_its_old_copy_can_go,
            ),
            ("starts quietly in the tray", starts_quietly_in_the_tray),
            (
                "a panic is logged without its message",
                a_panic_is_logged_without_its_message,
            ),
            (
                "speech is typed into the focused app",
                speech_is_typed_into_the_focused_app,
            ),
            (
                "history can be read, corrected and exported",
                history_can_be_read_corrected_and_exported,
            ),
            (
                "vocabulary, snippets, notes and rules are kept",
                vocabulary_snippets_notes_and_rules_are_kept,
            ),
            (
                "a speech server and cleanup model can be used",
                a_speech_server_and_cleanup_model_can_be_used,
            ),
            (
                "command mode rewrites the selection",
                command_mode_rewrites_the_selection,
            ),
            (
                "terminals get shift-paste and enter",
                terminals_get_shift_paste_and_enter,
            ),
            (
                "the tray pastes, copies and opens pages",
                the_tray_pastes_copies_and_opens_pages,
            ),
            (
                "the bar can start, cancel, retry and dismiss",
                the_bar_can_start_cancel_retry_and_dismiss,
            ),
            (
                "paused shortcuts belong to the shortcut recorder",
                paused_shortcuts_belong_to_the_shortcut_recorder,
            ),
            (
                "saving settings lets go of a held shortcut",
                saving_settings_lets_go_of_a_held_shortcut,
            ),
            (
                "a second launch controls the running app",
                a_second_launch_controls_the_running_app,
            ),
            (
                "updates are checked against the feed",
                updates_are_checked_against_the_feed,
            ),
            (
                "models can be listed, fetched and removed",
                models_can_be_listed_fetched_and_removed,
            ),
            ("the nightly review runs on request", the_nightly_review_runs_on_request),
            (
                "a busy worker drops shortcuts pressed meanwhile",
                a_busy_worker_drops_shortcuts_pressed_meanwhile,
            ),
            ("failures are shown on the bar", failures_are_shown_on_the_bar),
            (
                "a local model cleans up while listening",
                a_local_model_cleans_up_while_listening,
            ),
            (
                "settings change what the desktop does",
                settings_change_what_the_desktop_does,
            ),
            ("diagnostics can be exported", diagnostics_can_be_exported),
            (
                "forgetting everything clears the history",
                forgetting_everything_clears_the_history,
            ),
            ("old dictations expire while idle", old_dictations_expire_while_idle),
            (
                "quitting while a dictation is processed",
                quitting_while_a_dictation_is_processed,
            ),
        ];
        for (name, scenario) in scenarios {
            eprintln!("scenario: {name}");
            scenario(&world);
        }
    }
}

#[cfg(target_os = "linux")]
fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments.iter().any(|argument| argument == "--probe-devices") {
        std::process::exit(3);
    }
    let (server, panel, context) = linux::prepare();
    linux::require_requested_quit();
    let app = speechify_desktop::launch(vec!["speechify".into(), "--background".into()], context).unwrap();
    let handle = app.handle().clone();
    let events = support::Events::record(
        &handle,
        &[
            "bar",
            "level",
            "history-changed",
            "navigate",
            "bar-hover",
            "model-progress",
            "rewrite-progress",
            "teacher-finished",
        ],
    );
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(600));
        eprintln!("the desktop scenarios took longer than ten minutes");
        std::process::exit(2);
    });
    std::thread::spawn(move || {
        let world = linux::World {
            app: handle,
            server,
            panel,
            events,
            target: support::App::open("Notepad", "Shopping list"),
        };
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| linux::run(world))).is_err() {
            std::process::exit(1);
        }
    });
    speechify_desktop::run(app);
}

#[cfg(not(target_os = "linux"))]
fn main() {}
