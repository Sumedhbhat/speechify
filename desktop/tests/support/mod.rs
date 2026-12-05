#![allow(dead_code, unused_imports)]

#[path = "../../../packages/os/tests/support/mod.rs"]
pub mod desk;

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponse, InvokeResponseBody};
use tauri::webview::InvokeRequest;
use tauri::{AppHandle, Listener, Manager};

pub use desk::{eventually, App};

pub fn scratch() -> PathBuf {
    desk::root().join("desktop")
}

pub fn data_dir() -> PathBuf {
    scratch().join("data/org.sumedhbhat.speechify")
}

pub fn log_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn downloads_dir() -> PathBuf {
    scratch().join("home/Downloads")
}

pub fn autostart_file() -> PathBuf {
    scratch().join("home/.config/autostart/Speechify.desktop")
}

pub fn private_session() {
    desk::display();
    desk::sound();
    let root = scratch();
    std::fs::create_dir_all(&root).unwrap();
    for (name, folder) in [
        ("HOME", "home"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_RUNTIME_DIR", "runtime"),
    ] {
        let path = root.join(folder);
        std::fs::create_dir_all(&path).unwrap();
        std::env::set_var(name, path);
    }
    std::fs::create_dir_all(downloads_dir()).unwrap();
    std::fs::write(
        root.join("config/user-dirs.dirs"),
        "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\n",
    )
    .unwrap();
    let socket = root.join("bus");
    std::fs::write(
        root.join("bus.conf"),
        format!(
            "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \
             \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\
             <busconfig><type>session</type><listen>unix:path={}</listen>\
             <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
             <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            socket.display()
        ),
    )
    .unwrap();
    let mut address = String::new();
    BufReader::new(desk::guarded(
        "dbus-daemon",
        &[
            format!("--config-file={}", root.join("bus.conf").display()),
            "--nofork".into(),
            "--print-address=1".into(),
        ],
        &[],
    ))
    .read_line(&mut address)
    .unwrap();
    assert!(!address.trim().is_empty(), "dbus-daemon is needed for these tests");
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", address.trim());
    std::env::set_var("GDK_BACKEND", "x11");
    std::env::set_var("NO_AT_BRIDGE", "1");
    std::env::set_var("HTTPS_PROXY", "http://127.0.0.1:9");
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    let tools = root.join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    let wpctl = tools.join("wpctl");
    std::fs::write(
        &wpctl,
        format!(
            "#!/bin/sh\necho \"$*\" >> {log}\ncase \"$*\" in\nget-volume*) echo 'Volume: 0.40' ;;\n*\" 0\") sleep 0.5 ;;\nesac\n",
            log = root.join("wpctl.log").display()
        ),
    )
    .unwrap();
    std::process::Command::new("chmod")
        .arg("+x")
        .arg(&wpctl)
        .status()
        .unwrap();
    std::env::set_var(
        "PATH",
        format!("{}:{}", tools.display(), std::env::var("PATH").unwrap_or_default()),
    );
}

pub fn wpctl_calls() -> Vec<String> {
    std::fs::read_to_string(scratch().join("wpctl.log"))
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with("set-mute"))
        .map(String::from)
        .collect()
}

#[derive(Clone)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    pub delay: Duration,
}

impl Reply {
    pub fn json(body: Value) -> Reply {
        Reply {
            status: 200,
            body: body.to_string().into_bytes(),
            delay: Duration::ZERO,
        }
    }

    pub fn text(status: u16, body: &str) -> Reply {
        Reply {
            status,
            body: body.as_bytes().to_vec(),
            delay: Duration::ZERO,
        }
    }

    pub fn after(mut self, delay: Duration) -> Reply {
        self.delay = delay;
        self
    }
}

type Seen = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

#[derive(Clone)]
pub struct Server {
    port: u16,
    routes: Arc<Mutex<HashMap<String, Reply>>>,
    seen: Seen,
}

fn read_request(stream: &mut std::net::TcpStream) -> Option<(String, Vec<u8>)> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    let route = if method == "CONNECT" {
        method.to_string()
    } else {
        format!("{method} {}", parts.next()?.split('?').next()?)
    };
    let mut length = 0;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        if header.trim().is_empty() {
            break;
        }
        if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some((route, body))
}

impl Server {
    pub fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server {
            port: listener.local_addr().unwrap().port(),
            routes: Arc::default(),
            seen: Arc::default(),
        };
        let shared = server.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = shared.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let Some((route, body)) = read_request(&mut stream) else { return };
                    shared.seen.lock().unwrap().push((route.clone(), body));
                    let reply = shared
                        .routes
                        .lock()
                        .unwrap()
                        .get(&route)
                        .cloned()
                        .unwrap_or_else(|| Reply::text(404, "{\"error\": \"not found\"}"));
                    std::thread::sleep(reply.delay);
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        reply.status,
                        reply.body.len()
                    );
                    let _ = stream.write_all(&reply.body);
                });
            }
        });
        server
    }

    pub fn on(&self, route: &str, reply: Reply) {
        self.routes.lock().unwrap().insert(route.into(), reply);
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    pub fn requests(&self, route: &str) -> Vec<Vec<u8>> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|(seen, _)| seen == route)
            .map(|(_, body)| body.clone())
            .collect()
    }
}

pub fn invoke(app: &AppHandle, command: &str, arguments: Value) -> Result<Value, Value> {
    let window = app.get_webview_window("main").expect("the main window");
    let (sender, receiver) = mpsc::channel();
    let request = InvokeRequest {
        cmd: command.into(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: "tauri://localhost".parse().unwrap(),
        body: InvokeBody::Json(arguments),
        headers: Default::default(),
        invoke_key: app.invoke_key().into(),
    };
    window.as_ref().clone().on_message(
        request,
        Box::new(move |_, _, response, _, _| {
            let _ = sender.send(response);
        }),
    );
    match receiver.recv_timeout(Duration::from_secs(60)).expect("an answer") {
        InvokeResponse::Ok(InvokeResponseBody::Json(text)) => Ok(serde_json::from_str(&text).unwrap()),
        InvokeResponse::Ok(InvokeResponseBody::Raw(bytes)) => Ok(json!(bytes)),
        InvokeResponse::Err(error) => Err(error.0),
    }
}

pub fn call(app: &AppHandle, command: &str, arguments: Value) -> Value {
    invoke(app, command, arguments).unwrap_or_else(|error| panic!("{command} failed: {error}"))
}

pub fn refuse(app: &AppHandle, command: &str, arguments: Value) -> String {
    match invoke(app, command, arguments) {
        Ok(value) => panic!("{command} answered {value}"),
        Err(error) => error.as_str().map_or_else(|| error.to_string(), String::from),
    }
}

#[derive(Clone, Default)]
pub struct Events(Arc<Mutex<Vec<(String, Value)>>>);

impl Events {
    pub fn record(app: &AppHandle, names: &[&str]) -> Events {
        let events = Events::default();
        for name in names {
            let seen = events.0.clone();
            let name = name.to_string();
            app.listen_any(name.clone(), move |event| {
                let payload = serde_json::from_str(event.payload()).unwrap_or(Value::Null);
                seen.lock().unwrap().push((name.clone(), payload));
            });
        }
        events
    }

    pub fn all(&self, name: &str) -> Vec<Value> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(seen, _)| seen == name)
            .map(|(_, payload)| payload.clone())
            .collect()
    }

    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
    }

    pub fn wait(&self, name: &str, mut matches: impl FnMut(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(found) = self.all(name).into_iter().find(|payload| matches(payload)) {
                return found;
            }
            assert!(
                Instant::now() < deadline,
                "no {name} event matched; saw {:?}",
                self.all(name)
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn bar(&self, state: &str) -> Value {
        self.wait("bar", |bar| bar["state"] == state)
    }
}

pub mod panel {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use zbus::blocking::{connection, Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    struct Watcher(Arc<Mutex<Vec<(String, String)>>>);

    #[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
    impl Watcher {
        fn register_status_notifier_item(&self, service: String, #[zbus(header)] header: zbus::message::Header<'_>) {
            let sender = header.sender().map(|sender| sender.to_string()).unwrap_or_default();
            self.0.lock().unwrap().push((sender, service));
        }

        fn register_status_notifier_host(&self, _service: String) {}

        #[zbus(property)]
        fn registered_status_notifier_items(&self) -> Vec<String> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .map(|(_, service)| service.clone())
                .collect()
        }

        #[zbus(property)]
        fn is_status_notifier_host_registered(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn protocol_version(&self) -> i32 {
            0
        }
    }

    #[derive(serde::Deserialize, zbus::zvariant::Type)]
    struct Layout(i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

    pub struct Panel {
        connection: Connection,
        items: Arc<Mutex<Vec<(String, String)>>>,
    }

    fn labels(layout: &Value, found: &mut HashMap<String, i32>) {
        let Value::Structure(structure) = layout else { return };
        let fields = structure.fields();
        let (Some(Value::I32(id)), Some(Value::Dict(properties)), Some(Value::Array(children))) =
            (fields.first(), fields.get(1), fields.get(2))
        else {
            return;
        };
        if let Ok(Some(label)) = properties.get::<&str, String>(&"label") {
            found.insert(label, *id);
        }
        for child in children.iter() {
            match child {
                Value::Value(inner) => labels(inner, found),
                other => labels(other, found),
            }
        }
    }

    impl Panel {
        pub fn start() -> Panel {
            Panel::on(connection::Builder::session().unwrap())
        }

        pub fn start_on(address: &str) -> Panel {
            Panel::on(connection::Builder::address(address).unwrap())
        }

        fn on(builder: connection::Builder<'_>) -> Panel {
            let items = Arc::new(Mutex::new(Vec::new()));
            let connection = builder
                .name("org.kde.StatusNotifierWatcher")
                .unwrap()
                .serve_at("/StatusNotifierWatcher", Watcher(items.clone()))
                .unwrap()
                .build()
                .unwrap();
            Panel { connection, items }
        }

        fn menu(&self) -> Proxy<'_> {
            super::eventually("the tray icon", || !self.items.lock().unwrap().is_empty());
            let (sender, service) = self.items.lock().unwrap()[0].clone();
            let (destination, path) = if service.starts_with('/') {
                (sender, service)
            } else {
                (service, "/StatusNotifierItem".to_string())
            };
            let item = Proxy::new(
                &self.connection,
                destination.clone(),
                path,
                "org.kde.StatusNotifierItem",
            )
            .unwrap();
            let menu: OwnedObjectPath = item.get_property("Menu").unwrap();
            Proxy::new(&self.connection, destination, menu, "com.canonical.dbusmenu").unwrap()
        }

        pub fn entries(&self) -> HashMap<String, i32> {
            let menu = self.menu();
            let (_, layout): (u32, Layout) = menu.call("GetLayout", &(0i32, -1i32, Vec::<String>::new())).unwrap();
            let mut found = HashMap::new();
            for child in &layout.2 {
                labels(child, &mut found);
            }
            found
        }

        pub fn click(&self, label: &str) {
            let entries = self.entries();
            let id = *entries
                .get(label)
                .unwrap_or_else(|| panic!("no {label} in the tray menu: {entries:?}"));
            let menu = self.menu();
            let _: () = menu.call("Event", &(id, "clicked", Value::from(0i32), 0u32)).unwrap();
        }
    }
}

pub fn wav_seconds(path: &Path) -> f32 {
    let bytes = std::fs::metadata(path).unwrap().len();
    (bytes.saturating_sub(44)) as f32 / 2.0 / 16_000.0
}
