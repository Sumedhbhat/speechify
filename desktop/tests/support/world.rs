use super::desk;
use super::panel::Panel;
use super::{call, data_dir, log_dir, private_session, Events, Reply, Server};
use serde_json::{json, Value};
use speechify_core::catalog;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::AppHandle;

pub type Scenario = (&'static str, fn(&World));

pub static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn quit_was_requested() {
    if !QUIT_REQUESTED.load(Ordering::SeqCst) {
        eprintln!("Speechify exited before the scenarios asked it to quit");
        std::process::abort();
    }
}

extern "C" {
    fn atexit(callback: extern "C" fn()) -> std::ffi::c_int;
}

pub struct World {
    pub app: AppHandle,
    pub server: Server,
    pub panel: Panel,
    pub events: Events,
    pub target: desk::App,
}

pub fn install(source: &str, model: &catalog::Model) {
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

const REPLACED_MODEL: &str = "whisper-large-v3-turbo-Q8_0.gguf";
const OLD_RECORDING: &str = "An old recording";

fn seed_old_storage() {
    std::fs::write(data_dir().join("models").join(REPLACED_MODEL), b"replaced").unwrap();
    std::fs::create_dir_all(data_dir().join("audio")).unwrap();
    let speech: Vec<f32> = (0..16_000).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
    std::fs::write(
        data_dir().join("audio/old.wav"),
        speechify_core::audio::encode_wav(&speech),
    )
    .unwrap();
    speechify_core::store::Store::open(&data_dir().join("speechify.db"))
        .unwrap()
        .add_dictation(&speechify_core::store::Dictation {
            audio: "old.wav".into(),
            text: OLD_RECORDING.into(),
            created_at: chrono_free_now(),
            ..Default::default()
        })
        .unwrap();
}

pub fn chrono_free_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

pub fn old_storage_is_tidied_after_launch(world: &World) {
    let deadline = Instant::now() + Duration::from_secs(60);
    let old = loop {
        let old = history(world)
            .into_iter()
            .find(|dictation| dictation["text"] == OLD_RECORDING);
        let old = old.expect("the seeded dictation is kept");
        if old["audio"] == "old.flac" {
            break old;
        }
        assert!(Instant::now() < deadline, "the old recording was never compressed");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(!data_dir().join("audio/old.wav").exists());
    assert!(!data_dir().join("models").join(REPLACED_MODEL).exists());
    assert!(catalog::installed(&data_dir().join("models"), &catalog::dictation()));
    let played = call(&world.app, "dictation_audio", json!({"id": old["id"]}));
    assert!(played.as_str().unwrap().starts_with("data:audio/wav;base64,UklGR"));
    call(&world.app, "delete_dictations", json!({"ids": [old["id"]]}));
    assert!(!data_dir().join("audio/old.flac").exists());
}

pub fn feed(version: &str) -> Value {
    json!({
        "version": version,
        "notes": "Faster dictation",
        "pub_date": "2026-12-01T00:00:00Z",
        "platforms": {
            format!("linux-{}", std::env::consts::ARCH): {"url": "http://127.0.0.1:9/update.AppImage", "signature": "dW50cnVzdGVk"},
        },
    })
}

fn prepare() -> (Server, Panel, tauri::Context) {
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
    let panel = Panel::start();
    install("SPEECHIFY_TEST_STREAM_MODEL", &catalog::dictation());
    install("SPEECHIFY_TEST_MODEL", &catalog::teacher());
    seed_old_storage();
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

pub fn settings(world: &World, change: impl FnOnce(&mut Value)) {
    let mut settings = call(&world.app, "get_settings", json!({}));
    change(&mut settings);
    call(&world.app, "save_settings", json!({ "settings": settings }));
    std::thread::sleep(Duration::from_millis(200));
}

pub fn hold(world: &World, keys: &[&str], speech: &[i16]) {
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

pub fn pasted(world: &World) -> String {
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

pub fn finished(world: &World) {
    world.events.bar("done");
}

pub fn fresh(world: &World) {
    world.events.clear();
    world.target.calm();
    world.target.react("v", || {
        Some(format!("pasted:{}", desk::clipboard_text().unwrap_or_default()))
    });
}

pub fn history(world: &World) -> Vec<Value> {
    call(&world.app, "history", json!({"search": "", "limit": 50, "offset": 0}))
        .as_array()
        .unwrap()
        .clone()
}

pub fn diagnostics() -> String {
    let previous = std::fs::read_to_string(log_dir().join("diagnostics.previous.log")).unwrap_or_default();
    previous + &std::fs::read_to_string(log_dir().join("diagnostics.log")).unwrap_or_default()
}

pub fn quit_and(world: &World, meanwhile: impl FnOnce(&World)) {
    QUIT_REQUESTED.store(true, Ordering::SeqCst);
    world.panel.click("Quit Speechify");
    meanwhile(world);
    std::thread::sleep(Duration::from_secs(30));
    panic!("Speechify did not quit");
}

pub fn main(scenarios: Vec<Scenario>, before_launch: fn()) {
    if std::env::args().any(|argument| argument == "--probe-devices") {
        std::process::exit(3);
    }
    let (server, panel, context) = prepare();
    before_launch();
    assert_eq!(unsafe { atexit(quit_was_requested) }, 0);
    let app = speechify_desktop::launch(vec!["speechify".into(), "--background".into()], context).unwrap();
    let handle = app.handle().clone();
    let events = Events::record(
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
        std::thread::sleep(Duration::from_secs(600));
        eprintln!("the desktop scenarios took longer than ten minutes");
        std::process::exit(2);
    });
    std::thread::spawn(move || {
        let world = World {
            app: handle,
            server,
            panel,
            events,
            target: desk::App::open("Notepad", "Shopping list"),
        };
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for (name, scenario) in &scenarios {
                eprintln!("scenario: {name}");
                scenario(&world);
            }
        }));
        if run.is_err() {
            std::process::exit(1);
        }
    });
    speechify_desktop::run(app);
}
