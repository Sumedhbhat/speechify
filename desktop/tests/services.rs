#[cfg(target_os = "linux")]
mod support;

#[cfg(target_os = "linux")]
mod linux {
    use crate::support::desk::{self, Copier, Listener};
    use crate::support::world::*;
    use crate::support::*;
    use serde_json::{json, Value};
    use speechify_core::audio;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use tauri::{Manager, WebviewWindow};

    const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    fn base64(bytes: &[u8]) -> String {
        let mut encoded = String::new();
        for chunk in bytes.chunks(3) {
            let packed = chunk
                .iter()
                .enumerate()
                .fold(0u32, |packed, (at, byte)| packed | (*byte as u32) << (16 - 8 * at));
            for at in 0..4 {
                encoded.push(if at <= chunk.len() {
                    BASE64[(packed >> (18 - 6 * at) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        encoded
    }

    fn now() -> i64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
    }

    fn newest(world: &World, before: &Value) -> Value {
        let mut found = Value::Null;
        eventually("the dictation to be kept", || {
            found = history(world).first().cloned().unwrap_or(Value::Null);
            found["id"] != *before
        });
        found
    }

    fn newest_id(world: &World) -> Value {
        history(world)
            .first()
            .map_or(Value::Null, |dictation| dictation["id"].clone())
    }

    fn dictate_into(world: &World, sink: &str, speech: &[i16]) -> Value {
        let before = newest_id(world);
        fresh(world);
        world.target.focus();
        world.target.press("Shift_R");
        world.events.bar("listening");
        desk::say_into(sink, speech).wait().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        world.target.release("Shift_R");
        pasted(world);
        finished(world);
        newest(world, &before)
    }

    fn dictate(world: &World) -> Value {
        dictate_into(world, "room", &desk::tone(1.0, 0.5))
    }

    fn bar(world: &World) -> WebviewWindow {
        world.app.get_webview_window("bar").expect("the bar window")
    }

    fn placed(window: &WebviewWindow, width: u32, height: u32) {
        let expected = (width, (1280 - width as i32) / 2, 800 - height as i32 - 14);
        let mut seen = None;
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while std::time::Instant::now() < deadline {
            let (size, position) = (window.inner_size().unwrap(), window.outer_position().unwrap());
            seen = Some((size.width, position.x, position.y));
            if seen == Some(expected) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the bar is at {seen:?}, not {expected:?}");
    }

    fn audio_file(dictation: &Value) -> std::path::PathBuf {
        data_dir().join("audio").join(dictation["audio"].as_str().unwrap())
    }

    fn requests_naming(world: &World, route: &str, model: &str) -> usize {
        world
            .server
            .requests(route)
            .iter()
            .filter(|body| String::from_utf8_lossy(body).contains(&format!("\"{model}\"")))
            .count()
    }

    fn a_speech_server_is_reported_as_the_speech_device(world: &World) {
        eventually("the windows", || world.app.get_webview_window("main").is_some());
        settings(world, |settings| {
            settings["speech"]["remote_url"] = json!(world.server.url("/v1"));
            settings["rewrite"]["enabled"] = json!(false);
            settings["rewrite"]["url"] = json!(world.server.url(""));
            settings["rewrite"]["min_words"] = json!(1);
            settings["sounds"] = json!(false);
            settings["launch_at_login"] = json!(false);
        });
        eventually("the speech server", || {
            let status = call(&world.app, "get_status", json!({}));
            status["speech_ready"] == true && status["speech_device"] == format!("server {}", world.server.url("/v1"))
        });
        assert_eq!(call(&world.app, "get_status", json!({}))["speech_error"], "");
    }

    fn the_idle_bar_sits_at_the_bottom_centre(world: &World) {
        let bar = bar(world);
        eventually("the idle bar", || bar.is_visible().unwrap_or(false));
        placed(&bar, 220, 48);
    }

    fn the_bar_grows_while_listening_and_a_finished_dictation_refreshes_the_history(world: &World) {
        fresh(world);
        world.target.focus();
        world.target.press("Shift_R");
        world.events.bar("listening");
        let bar = bar(world);
        placed(&bar, 260, 64);
        assert!(world.events.all("history-changed").is_empty());
        desk::say(&desk::tone(0.6, 0.5)).wait().unwrap();
        world.target.release("Shift_R");
        pasted(world);
        let done = world.events.bar("done");
        assert!(done["words"].as_u64().unwrap() > 0, "{done}");
        world.events.wait("history-changed", |_| true);
        call(&world.app, "bar_action", json!({"action": "dismiss"}));
        placed(&bar, 220, 48);
    }

    fn an_idle_bar_that_need_not_show_stays_hidden_until_a_dictation(world: &World) {
        settings(world, |settings| settings["show_bar_always"] = json!(false));
        let bar = bar(world);
        eventually("the bar to hide", || !bar.is_visible().unwrap());
        std::thread::sleep(Duration::from_secs(3));
        assert!(!bar.is_visible().unwrap());
        fresh(world);
        world.target.focus();
        world.target.press("Shift_R");
        world.events.bar("listening");
        eventually("the bar to show", || bar.is_visible().unwrap());
        placed(&bar, 260, 64);
        desk::say(&desk::tone(0.6, 0.5)).wait().unwrap();
        world.target.release("Shift_R");
        pasted(world);
        finished(world);
        settings(world, |settings| settings["show_bar_always"] = json!(true));
        eventually("the bar to show", || bar.is_visible().unwrap());
    }

    fn paused_shortcuts_are_ignored_and_come_back_when_unpaused(world: &World) {
        fresh(world);
        world.target.focus();
        for _ in 0..3 {
            call(&world.app, "pause_shortcuts", json!({"paused": true}));
            world.target.press("Shift_R");
            std::thread::sleep(Duration::from_millis(300));
            call(&world.app, "pause_shortcuts", json!({"paused": false}));
            std::thread::sleep(Duration::from_millis(300));
            world.target.release("Shift_R");
            std::thread::sleep(Duration::from_millis(300));
        }
        assert!(world.events.all("bar").is_empty(), "{:?}", world.events.all("bar"));
        dictate(world);
    }

    fn the_chosen_microphone_is_recorded_at_sixteen_kilohertz(world: &World) {
        settings(world, |settings| {
            settings["microphone"] = json!("Booth microphone");
            settings["keep_audio"] = json!(true);
        });
        let dictation = dictate_into(world, "booth", &desk::tone(1.0, 0.5));
        let bytes = std::fs::read(audio_file(&dictation)).unwrap();
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1);
        assert_eq!(u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]), 16_000);
        let samples = audio::decode_wav(&bytes).unwrap();
        let seconds = samples.len() as f32 / 16_000.0;
        assert!((1.0..6.0).contains(&seconds), "{seconds}");
        let peak = samples.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!(peak > 0.3, "{peak}");
        let levels = world.events.all("level");
        let duration_ms = dictation["duration_ms"].as_u64().unwrap();
        assert!(levels.len() >= 5, "{levels:?}");
        assert!(
            levels.len() as u64 <= duration_ms / 45 + 2,
            "{} in {duration_ms} ms",
            levels.len()
        );
        assert!(levels
            .iter()
            .all(|level| (0.0..=1.0).contains(&level.as_f64().unwrap())));
        assert!(levels.iter().any(|level| level.as_f64().unwrap() > 0.0));
        settings(world, |settings| settings["microphone"] = json!(""));
    }

    fn kept_recordings_play_back_and_go_with_their_dictation(world: &World) {
        let dictation = dictate(world);
        let name = dictation["audio"].as_str().unwrap();
        assert!(name.starts_with(&format!("{}-", dictation["created_at"])), "{name}");
        assert!(name.ends_with(".wav"), "{name}");
        let file = audio_file(&dictation);
        let played = call(&world.app, "dictation_audio", json!({"id": dictation["id"]}));
        assert_eq!(
            played,
            json!(format!(
                "data:audio/wav;base64,{}",
                base64(&std::fs::read(&file).unwrap())
            ))
        );
        call(&world.app, "delete_dictations", json!({"ids": [dictation["id"]]}));
        assert!(!file.exists());
        let lost = dictate(world);
        std::fs::remove_file(audio_file(&lost)).unwrap();
        assert_eq!(
            call(&world.app, "dictation_audio", json!({"id": lost["id"]})),
            json!("")
        );
        settings(world, |settings| settings["keep_audio"] = json!(false));
        let files = std::fs::read_dir(data_dir().join("audio")).unwrap().count();
        let unkept = dictate(world);
        assert_eq!(unkept["audio"], "");
        assert_eq!(
            call(&world.app, "dictation_audio", json!({"id": unkept["id"]})),
            json!("")
        );
        assert_eq!(std::fs::read_dir(data_dir().join("audio")).unwrap().count(), files);
        settings(world, |settings| settings["keep_audio"] = json!(true));
    }

    fn dictations_carry_the_local_time_and_how_long_they_took(world: &World) {
        let began = now();
        let dictation = dictate(world);
        let created = dictation["created_at"].as_i64().unwrap();
        assert!((began - 1..=now() + 1).contains(&created), "{created}");
        assert_eq!(dictation["offset_min"], 330);
        let duration_ms = dictation["duration_ms"].as_u64().unwrap();
        assert!((1_000..10_000).contains(&duration_ms), "{duration_ms}");
    }

    fn the_destination_is_the_active_window(world: &World) {
        let process = std::env::current_exe()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let dictation = dictate(world);
        assert_eq!(dictation["app"], "Notepad");
        assert_eq!(dictation["title"], "Shopping list");
        assert_eq!(dictation["process"], json!(process));
        let before = newest_id(world);
        fresh(world);
        world.target.focus();
        world.target.forget_active_window();
        world.target.press("Shift_R");
        world.events.bar("listening");
        desk::say(&desk::tone(1.0, 0.5)).wait().unwrap();
        world.target.release("Shift_R");
        pasted(world);
        finished(world);
        let unknown = newest(world, &before);
        assert_eq!(
            (&unknown["app"], &unknown["process"], &unknown["title"]),
            (&json!(""), &json!(""), &json!(""))
        );
        world.target.focus();
    }

    fn pasting_types_ctrl_v_and_puts_the_clipboard_back(world: &World) {
        let mut copier = Copier::new();
        copier.copy("copied before dictating");
        dictate(world);
        let seen = world.target.seen();
        let paste = seen.iter().position(|key| key == "+v").unwrap();
        assert_eq!(seen[paste - 1], "+Control_L");
        assert_eq!(seen[paste + 1], "pasted:Hello from the server. ");
        eventually("the clipboard to be put back", || {
            desk::clipboard_text().as_deref() == Some("copied before dictating")
        });
    }

    fn copying_the_last_dictation_keeps_it_on_the_clipboard(world: &World) {
        fresh(world);
        world.panel.click("Copy last dictation");
        world
            .events
            .wait("bar", |bar| bar["message"] == "Copied your last dictation");
        assert_eq!(desk::clipboard_text().as_deref(), Some("Hello from the server."));
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(desk::clipboard_text().as_deref(), Some("Hello from the server."));
    }

    fn nothing_is_heard_or_muted_when_sounds_are_off(world: &World) {
        settings(world, |settings| {
            settings["sounds"] = json!(false);
            settings["mute_while_dictating"] = json!(false);
        });
        let speaker = Listener::speaker();
        dictate(world);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(speaker.peak(), 0);
        assert!(wpctl_calls().is_empty(), "{:?}", wpctl_calls());
    }

    fn chimes_are_heard_and_other_sound_is_muted_only_while_listening(world: &World) {
        settings(world, |settings| {
            settings["sounds"] = json!(true);
            settings["mute_while_dictating"] = json!(true);
        });
        let speaker = Listener::speaker();
        fresh(world);
        world.target.focus();
        world.target.press("Shift_R");
        world.events.bar("listening");
        eventually("the start chime", || speaker.peak() > 0);
        eventually("muting", || wpctl_calls() == ["set-mute @DEFAULT_AUDIO_SINK@ 1"]);
        desk::say(&desk::tone(1.0, 0.5)).wait().unwrap();
        world.target.release("Shift_R");
        pasted(world);
        finished(world);
        eventually("unmuting", || {
            wpctl_calls() == ["set-mute @DEFAULT_AUDIO_SINK@ 1", "set-mute @DEFAULT_AUDIO_SINK@ 0"]
        });
        settings(world, |settings| {
            settings["sounds"] = json!(false);
            settings["mute_while_dictating"] = json!(false);
        });
    }

    fn a_local_model_names_the_device_it_runs_on(world: &World) {
        settings(world, |settings| settings["speech"]["remote_url"] = json!(""));
        eventually("the local model", || {
            let status = call(&world.app, "get_status", json!({}));
            status["speech_ready"] == true
                && status["speech_device"]
                    .as_str()
                    .is_some_and(|device| !device.is_empty() && !device.starts_with("server"))
        });
        settings(world, |settings| {
            settings["speech"]["remote_url"] = json!(world.server.url("/v1"))
        });
        eventually("the speech server", || {
            call(&world.app, "get_status", json!({}))["speech_device"] == format!("server {}", world.server.url("/v1"))
        });
    }

    fn cleanup_uses_the_chosen_model_and_wakes_it_at_most_every_four_minutes(world: &World) {
        let chats = world.server.requests("POST /api/chat").len();
        dictate(world);
        assert_eq!(world.server.requests("POST /api/chat").len(), chats);
        assert!(world.server.requests("POST /api/generate").is_empty());
        settings(world, |settings| settings["rewrite"]["enabled"] = json!(true));
        dictate(world);
        eventually("the cleanup model to be woken", || {
            world.server.requests("POST /api/generate").len() == 1
        });
        assert_eq!(requests_naming(world, "POST /api/chat", "qwen3:1.7b"), 1);
        settings(world, |settings| {
            settings["rewrite"]["model"] = json!("qwen3.5:9b-q4_K_M")
        });
        dictate(world);
        assert_eq!(requests_naming(world, "POST /api/chat", "qwen3.5:9b-q4_K_M"), 1);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(world.server.requests("POST /api/generate").len(), 1);
        settings(world, |settings| settings["rewrite"]["model"] = json!("qwen3:1.7b"));
    }

    fn the_review_cleans_up_with_the_larger_model_only_when_the_server_has_it(world: &World) {
        call(&world.app, "delete_dictations", json!({"ids": null}));
        dictate_into(world, "room", &desk::speech());
        let teacher_model = "qwen3.5:9b-q4_K_M";
        settings(world, |settings| settings["rewrite"]["model"] = json!("qwen3:1.7b"));
        let asked = requests_naming(world, "POST /api/chat", teacher_model);
        world.events.clear();
        call(&world.app, "run_teacher", json!({}));
        let finished = world.events.wait("teacher-finished", |_| true);
        assert_eq!(finished["error"], "", "{finished}");
        assert_eq!(finished["report"]["reviewed"], 1, "{finished}");
        assert_eq!(requests_naming(world, "POST /api/chat", teacher_model), asked + 1);
        world.server.on(
            "GET /api/tags",
            Reply::json(json!({"models": [{"name": "qwen3:1.7b"}]})),
        );
        call(&world.app, "delete_dictations", json!({"ids": null}));
        dictate_into(world, "room", &desk::speech());
        world.events.clear();
        call(&world.app, "run_teacher", json!({}));
        let finished = world.events.wait("teacher-finished", |_| true);
        assert_eq!(finished["report"]["reviewed"], 1, "{finished}");
        assert_eq!(requests_naming(world, "POST /api/chat", teacher_model), asked + 1);
        world.server.on(
            "GET /api/tags",
            Reply::json(json!({"models": [{"name": "qwen3:1.7b"}, {"name": teacher_model}]})),
        );
    }

    fn failures_are_logged_by_stage_without_what_was_said(world: &World) {
        world
            .server
            .on("POST /api/chat", Reply::text(500, "{\"error\": \"overloaded\"}"));
        let dictation = dictate(world);
        assert_eq!(dictation["rewritten"], false);
        world.server.on(
            "POST /api/chat",
            Reply::json(json!({"message": {"role": "assistant", "content": "Hello from the server."}, "done": true})),
        );
        world.server.on(
            "POST /v1/audio/transcriptions",
            Reply::text(500, "{\"error\": \"overloaded\"}"),
        );
        fresh(world);
        hold(world, &["Shift_R"], &desk::tone(1.0, 0.5));
        world.events.wait("bar", |bar| bar["error"] == true);
        world.server.on(
            "POST /v1/audio/transcriptions",
            Reply::json(json!({"text": "hello from the server"})),
        );
        let log = diagnostics();
        for stage in [
            "stage=rewrite error",
            "stage=rewrite ok",
            "stage=speech.transcribe error",
            "stage=speech.transcribe ok",
            "stage=speech.detect ok",
            "stage=capture.start ok",
            "stage=typing.paste ok",
            "stage=bar error_notice",
        ] {
            assert!(log.contains(stage), "{stage}");
        }
        let lowered = log.to_lowercase();
        for said in ["hello from the server", "country", "overloaded"] {
            assert!(!lowered.contains(said), "{said}");
        }
    }

    fn the_tray_quits_speechify(world: &World) {
        quit_and(world, |_| {});
    }

    pub fn scenarios() -> Vec<Scenario> {
        vec![
            (
                "engines: a speech server is reported as the speech device",
                a_speech_server_is_reported_as_the_speech_device,
            ),
            (
                "overlay: the idle bar sits at the bottom centre",
                the_idle_bar_sits_at_the_bottom_centre,
            ),
            (
                "overlay: the bar grows while listening and a finished dictation refreshes the history",
                the_bar_grows_while_listening_and_a_finished_dictation_refreshes_the_history,
            ),
            (
                "overlay: an idle bar that need not show stays hidden until a dictation",
                an_idle_bar_that_need_not_show_stays_hidden_until_a_dictation,
            ),
            (
                "key poller: paused shortcuts are ignored and come back when unpaused",
                paused_shortcuts_are_ignored_and_come_back_when_unpaused,
            ),
            (
                "microphone: the chosen microphone is recorded at 16 kHz",
                the_chosen_microphone_is_recorded_at_sixteen_kilohertz,
            ),
            (
                "audio files: kept recordings play back and go with their dictation",
                kept_recordings_play_back_and_go_with_their_dictation,
            ),
            (
                "time: dictations carry the local time and how long they took",
                dictations_carry_the_local_time_and_how_long_they_took,
            ),
            (
                "focused app: the destination is the active window",
                the_destination_is_the_active_window,
            ),
            (
                "paster: pasting types Ctrl+V and puts the clipboard back",
                pasting_types_ctrl_v_and_puts_the_clipboard_back,
            ),
            (
                "clipboard: copying the last dictation keeps it on the clipboard",
                copying_the_last_dictation_keeps_it_on_the_clipboard,
            ),
            (
                "sounds: nothing is heard or muted when sounds are off",
                nothing_is_heard_or_muted_when_sounds_are_off,
            ),
            (
                "sounds: chimes are heard and other sound is muted only while listening",
                chimes_are_heard_and_other_sound_is_muted_only_while_listening,
            ),
            (
                "engines: a local model names the device it runs on",
                a_local_model_names_the_device_it_runs_on,
            ),
            (
                "engines: cleanup uses the chosen model and wakes it at most every four minutes",
                cleanup_uses_the_chosen_model_and_wakes_it_at_most_every_four_minutes,
            ),
            (
                "engines: the review cleans up with the larger model only when the server has it",
                the_review_cleans_up_with_the_larger_model_only_when_the_server_has_it,
            ),
            (
                "diagnosed: failures are logged by stage without what was said",
                failures_are_logged_by_stage_without_what_was_said,
            ),
            ("the tray quits Speechify", the_tray_quits_speechify),
        ]
    }
}

#[cfg(target_os = "linux")]
fn main() {
    support::world::main(linux::scenarios(), || std::env::set_var("TZ", "IST-5:30"));
}

#[cfg(not(target_os = "linux"))]
fn main() {}
