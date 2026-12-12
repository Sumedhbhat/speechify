#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, InputFocus, PropMode, SelectionNotifyEvent, WindowClass,
    SELECTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

static GUARDS: Mutex<Vec<Child>> = Mutex::new(Vec::new());
static ROOT: OnceLock<PathBuf> = OnceLock::new();
static SERIAL: Mutex<()> = Mutex::new(());

pub const RATE: u32 = 16_000;

pub fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn guarded(program: &str, args: &[String], envs: &[(&str, String)]) -> ChildStdout {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(r#""$0" "$@" & child=$!; exec 1>&-; read _; kill $child; wait $child"#)
        .arg(program)
        .args(args)
        .envs(envs.iter().map(|(name, value)| (*name, value.as_str())))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(std::fs::File::create(log_of(program)).unwrap())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    GUARDS.lock().unwrap().push(child);
    stdout
}

fn log_of(program: &str) -> PathBuf {
    root().join(format!("{program}.log"))
}

fn output_of(program: &str) -> String {
    std::fs::read_to_string(log_of(program)).unwrap_or_default()
}

pub fn first_line(program: &str, args: &[String]) -> String {
    let stdout = guarded(program, args, &[]);
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stdout).read_line(&mut line);
        let _ = sender.send(line);
    });
    let line = receiver.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|_| {
        panic!(
            "{program} started but printed nothing for 20 seconds. Its output:\n{}",
            output_of(program)
        )
    });
    assert!(
        !line.trim().is_empty(),
        "{program} did not start; these tests need it installed. Its output:\n{}",
        output_of(program)
    );
    line.trim().to_string()
}

pub fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn root() -> &'static Path {
    ROOT.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("speechify-os-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    })
}

pub fn display() {
    start_display(&[]);
}

pub fn display_without_key_injection() {
    start_display(&["-extension", "XTEST"]);
}

fn start_display(extra: &[&str]) {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let mut args = [
            "-displayfd",
            "1",
            "-screen",
            "0",
            "1280x800x24",
            "-nolisten",
            "tcp",
            "-noreset",
        ]
        .map(String::from)
        .to_vec();
        args.extend(extra.iter().map(|arg| arg.to_string()));
        let number = first_line("Xvfb", &args);
        std::env::set_var("DISPLAY", format!(":{number}"));
        std::env::remove_var("WAYLAND_DISPLAY");
        std::env::set_var("XDG_SESSION_TYPE", "x11");
    });
}

pub fn sound() {
    start_sound("{ type asym playback.pcm \"speaker\" capture.pcm \"mic\" }");
}

pub fn sound_with_unplugged_defaults() {
    start_sound("\"broken\"");
}

fn start_sound(default: &str) {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let root = root().join("pulse");
        std::fs::create_dir_all(root.join("state")).unwrap();
        let socket = root.join("socket");
        let args = [
            "-n",
            "--daemonize=no",
            "--exit-idle-time=-1",
            "--use-pid-file=no",
            "-L",
            &format!("module-native-protocol-unix socket={} auth-anonymous=1", socket.display()),
            "-L",
            "module-null-sink sink_name=speaker rate=48000",
            "-L",
            "module-null-sink sink_name=room rate=48000",
            "-L",
            "module-null-sink sink_name=booth rate=48000",
        ]
        .map(String::from);
        let envs = [
            ("PULSE_RUNTIME_PATH", root.display().to_string()),
            ("PULSE_STATE_PATH", root.join("state").display().to_string()),
            ("HOME", root.display().to_string()),
            ("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}", root.join("no-bus").display())),
        ];
        guarded("pulseaudio", &args, &envs);
        let server = format!("unix:{}", socket.display());
        wait_for("PulseAudio", || {
            Command::new("pactl")
                .arg("info")
                .env("PULSE_SERVER", &server)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        });
        std::env::set_var("PULSE_SERVER", &server);
        let config = root.join("alsa.conf");
        std::fs::write(
            &config,
            format!(
                "ctl.hw {{ @args [ CARD ] @args.CARD {{ type string }} type hw card $CARD }}\n\
                 pcm.booth {{ type pulse server \"{server}\" device \"booth.monitor\" hint {{ show on description \"Booth microphone\" }} }}\n\
                 pcm.mic {{ type pulse server \"{server}\" device \"room.monitor\" hint {{ show on description \"Test microphone\" }} }}\n\
                 pcm.speaker {{ type pulse server \"{server}\" device \"speaker\" hint {{ show on description \"Test speaker\" }} }}\n\
                 pcm.unplugged {{ type pulse server \"{server}\" device \"missing\" hint {{ show on description \"Unplugged microphone\" }} }}\n\
                 pcm.broken {{ type hw card 99 device 0 }}\n\
                 pcm.!default {default}\n"
            ),
        )
        .unwrap();
        std::env::set_var("ALSA_CONFIG_PATH", &config);
    });
}

pub fn speech() -> Vec<i16> {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../packages/core/tests/fixtures/jfk.wav"
    ))
    .or_else(|_| std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/jfk.wav")))
    .unwrap();
    let data = bytes.windows(4).position(|window| window == b"data").unwrap() + 8;
    bytes[data..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect()
}

pub fn tone(seconds: f32, amplitude: f32) -> Vec<i16> {
    (0..(RATE as f32 * seconds) as usize)
        .map(|index| {
            let phase = index as f32 * 440.0 * std::f32::consts::TAU / RATE as f32;
            (phase.sin() * amplitude * i16::MAX as f32) as i16
        })
        .collect()
}

fn raw(samples: &[i16]) -> PathBuf {
    let path = root().join(format!("sound-{}.raw", samples.len()));
    std::fs::write(
        &path,
        samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect::<Vec<_>>(),
    )
    .unwrap();
    path
}

pub fn say(samples: &[i16]) -> std::process::Child {
    say_into("room", samples)
}

pub fn say_into(sink: &str, samples: &[i16]) -> std::process::Child {
    Command::new("pacat")
        .args(["--playback", "--format=s16le", "--rate=16000", "--channels=1", "--raw"])
        .arg(format!("--device={sink}"))
        .arg(raw(samples))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

pub struct Listener {
    child: std::process::Child,
    samples: Arc<Mutex<Vec<i16>>>,
}

impl Listener {
    pub fn speaker() -> Listener {
        let mut child = Command::new("parec")
            .args([
                "--device=speaker.monitor",
                "--format=s16le",
                "--rate=16000",
                "--channels=1",
                "--raw",
                "--latency-msec=20",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let samples = Arc::new(Mutex::new(Vec::new()));
        let heard = samples.clone();
        std::thread::spawn(move || {
            let mut buffer = [0u8; 3200];
            while let Ok(read) = stdout.read(&mut buffer) {
                if read == 0 {
                    return;
                }
                heard.lock().unwrap().extend(
                    buffer[..read]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| i16::from_le_bytes(*pair)),
                );
            }
        });
        let listener = Listener { child, samples };
        wait_for("the speaker monitor", || !listener.samples.lock().unwrap().is_empty());
        listener
    }

    pub fn peak(&self) -> i16 {
        self.samples
            .lock()
            .unwrap()
            .iter()
            .map(|sample| sample.saturating_abs())
            .max()
            .unwrap_or(0)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const KEYSYMS: &[(&str, u32)] = &[
    ("Control_L", 0xffe3),
    ("Control_R", 0xffe4),
    ("Shift_L", 0xffe1),
    ("Shift_R", 0xffe2),
    ("Alt_L", 0xffe9),
    ("Alt_R", 0xffea),
    ("Super_L", 0xffeb),
    ("Super_R", 0xffec),
    ("ISO_Level3_Shift", 0xfe03),
    ("Caps_Lock", 0xffe5),
    ("space", 0x20),
    ("Return", 0xff0d),
    ("Escape", 0xff1b),
    ("Tab", 0xff09),
    ("Insert", 0xff63),
    ("Left", 0xff51),
    ("F5", 0xffc2),
    ("a", 0x61),
    ("c", 0x63),
    ("v", 0x76),
    ("z", 0x7a),
    ("5", 0x35),
];

type Reaction = Box<dyn FnMut() -> Option<String> + Send>;

#[derive(Default)]
struct State {
    seen: Vec<String>,
    reactions: HashMap<String, Reaction>,
    on_owner_change: Option<Box<dyn FnMut() + Send>>,
    offer: Option<Vec<u8>>,
}

pub struct App {
    connection: Arc<RustConnection>,
    window: u32,
    root: u32,
    min_keycode: u8,
    keysyms_per_keycode: u8,
    keysyms: Vec<u32>,
    state: Arc<Mutex<State>>,
}

fn atom(connection: &RustConnection, name: &str) -> u32 {
    connection
        .intern_atom(false, name.as_bytes())
        .unwrap()
        .reply()
        .unwrap()
        .atom
}

impl App {
    pub fn open(class: &str, title: &str) -> App {
        display();
        let (connection, screen) = x11rb::connect(None).unwrap();
        let connection = Arc::new(connection);
        let setup = connection.setup();
        let root = setup.roots[screen].root;
        let (min_keycode, max_keycode) = (setup.min_keycode, setup.max_keycode);
        let mapping = connection
            .get_keyboard_mapping(min_keycode, max_keycode - min_keycode + 1)
            .unwrap()
            .reply()
            .unwrap();
        let window = connection.generate_id().unwrap();
        connection
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                root,
                0,
                0,
                320,
                200,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE),
            )
            .unwrap();
        connection
            .change_property8(
                PropMode::REPLACE,
                window,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                format!("{}\0{class}\0", class.to_lowercase()).as_bytes(),
            )
            .unwrap();
        let utf8 = atom(&connection, "UTF8_STRING");
        connection
            .change_property8(
                PropMode::REPLACE,
                window,
                atom(&connection, "_NET_WM_NAME"),
                utf8,
                title.as_bytes(),
            )
            .unwrap();
        connection
            .change_property32(
                PropMode::REPLACE,
                window,
                atom(&connection, "_NET_WM_PID"),
                AtomEnum::CARDINAL,
                &[std::process::id()],
            )
            .unwrap();
        connection.map_window(window).unwrap();
        connection.sync().unwrap();
        let app = App {
            connection,
            window,
            root,
            min_keycode,
            keysyms_per_keycode: mapping.keysyms_per_keycode,
            keysyms: mapping.keysyms,
            state: Arc::new(Mutex::new(State::default())),
        };
        app.focus();
        app.listen();
        app
    }

    pub fn focus(&self) {
        self.connection
            .set_input_focus(InputFocus::PARENT, self.window, x11rb::CURRENT_TIME)
            .unwrap();
        self.connection
            .change_property32(
                PropMode::REPLACE,
                self.root,
                atom(&self.connection, "_NET_ACTIVE_WINDOW"),
                AtomEnum::WINDOW,
                &[self.window],
            )
            .unwrap();
        self.connection.sync().unwrap();
    }

    pub fn belong_to(&self, pid: u32) {
        self.connection
            .change_property32(
                PropMode::REPLACE,
                self.window,
                atom(&self.connection, "_NET_WM_PID"),
                AtomEnum::CARDINAL,
                &[pid],
            )
            .unwrap();
        self.connection.sync().unwrap();
    }

    pub fn forget_active_window(&self) {
        self.connection
            .delete_property(self.root, atom(&self.connection, "_NET_ACTIVE_WINDOW"))
            .unwrap();
        self.connection.sync().unwrap();
    }

    pub fn keycode_of(&self, name: &str) -> u8 {
        self.keycode(name)
    }

    fn keycode(&self, name: &str) -> u8 {
        let keysym = KEYSYMS.iter().find(|(known, _)| *known == name).unwrap().1;
        let index = self
            .keysyms
            .chunks(self.keysyms_per_keycode as usize)
            .position(|symbols| symbols.first() == Some(&keysym))
            .unwrap_or_else(|| panic!("no key produces {name}"));
        self.min_keycode + index as u8
    }

    fn name(&self, keycode: u8) -> String {
        let keysym = self
            .keysyms
            .get((keycode - self.min_keycode) as usize * self.keysyms_per_keycode as usize)
            .copied()
            .unwrap_or(0);
        KEYSYMS
            .iter()
            .find(|(_, known)| *known == keysym)
            .map_or_else(|| format!("{keysym:#x}"), |(name, _)| name.to_string())
    }

    fn fake(&self, kind: u8, keycode: u8) {
        self.connection
            .xtest_fake_input(kind, keycode, x11rb::CURRENT_TIME, x11rb::NONE, 0, 0, 0)
            .unwrap();
        self.connection.sync().unwrap();
    }

    pub fn press(&self, name: &str) {
        self.fake(x11rb::protocol::xproto::KEY_PRESS_EVENT, self.keycode(name));
    }

    pub fn release(&self, name: &str) {
        self.fake(x11rb::protocol::xproto::KEY_RELEASE_EVENT, self.keycode(name));
    }

    pub fn move_pointer(&self, x: i16, y: i16) {
        self.connection
            .xtest_fake_input(
                x11rb::protocol::xproto::MOTION_NOTIFY_EVENT,
                0,
                x11rb::CURRENT_TIME,
                self.root,
                x,
                y,
                0,
            )
            .unwrap();
        self.connection.sync().unwrap();
    }

    pub fn press_code(&self, keycode: u8) {
        self.fake(x11rb::protocol::xproto::KEY_PRESS_EVENT, keycode);
    }

    pub fn release_code(&self, keycode: u8) {
        self.fake(x11rb::protocol::xproto::KEY_RELEASE_EVENT, keycode);
    }

    pub fn unmapped_keycode(&self) -> u8 {
        let index = self
            .keysyms
            .chunks(self.keysyms_per_keycode as usize)
            .position(|symbols| symbols.iter().all(|symbol| *symbol == 0))
            .unwrap();
        self.min_keycode + index as u8
    }

    pub fn react(&self, key: &str, reaction: impl FnMut() -> Option<String> + Send + 'static) {
        self.state
            .lock()
            .unwrap()
            .reactions
            .insert(key.into(), Box::new(reaction));
    }

    pub fn calm(&self) {
        let mut state = self.state.lock().unwrap();
        state.reactions.clear();
        state.on_owner_change = None;
        state.seen.clear();
    }

    pub fn on_clipboard_taken(&self, reaction: impl FnMut() + Send + 'static) {
        let clipboard = atom(&self.connection, "CLIPBOARD");
        self.connection.xfixes_query_version(5, 0).unwrap().reply().unwrap();
        self.connection
            .xfixes_select_selection_input(self.window, clipboard, SelectionEventMask::SET_SELECTION_OWNER)
            .unwrap();
        self.connection.sync().unwrap();
        self.state.lock().unwrap().on_owner_change = Some(Box::new(reaction));
    }

    pub fn offer_clipboard(&self, bytes: &[u8]) {
        self.state.lock().unwrap().offer = Some(bytes.to_vec());
        self.connection
            .set_selection_owner(self.window, atom(&self.connection, "CLIPBOARD"), x11rb::CURRENT_TIME)
            .unwrap();
        self.connection.sync().unwrap();
    }

    pub fn seen(&self) -> Vec<String> {
        self.state.lock().unwrap().seen.clone()
    }

    pub fn wait_until_seen(&self, entry: &str) {
        wait_for(entry, || self.seen().iter().any(|seen| seen == entry));
    }

    fn listen(&self) {
        let connection = self.connection.clone();
        let state = self.state.clone();
        let names: HashMap<u8, String> = (self.min_keycode..=u8::MAX)
            .filter(|code| {
                ((code - self.min_keycode) as usize) * (self.keysyms_per_keycode as usize) < self.keysyms.len()
            })
            .map(|code| (code, self.name(code)))
            .collect();
        let targets = atom(&connection, "TARGETS");
        let utf8 = atom(&connection, "UTF8_STRING");
        std::thread::spawn(move || {
            while let Ok(event) = connection.wait_for_event() {
                match event {
                    Event::KeyPress(press) => {
                        let name = names.get(&press.detail).cloned().unwrap_or_default();
                        let mut state = state.lock().unwrap();
                        state.seen.push(format!("+{name}"));
                        if let Some(reaction) = state.reactions.get_mut(&name) {
                            if let Some(entry) = reaction() {
                                state.seen.push(entry);
                            }
                        }
                    }
                    Event::KeyRelease(release) => {
                        let name = names.get(&release.detail).cloned().unwrap_or_default();
                        state.lock().unwrap().seen.push(format!("-{name}"));
                    }
                    Event::XfixesSelectionNotify(_) => {
                        if let Some(reaction) = state.lock().unwrap().on_owner_change.as_mut() {
                            reaction();
                        }
                    }
                    Event::SelectionRequest(request) => {
                        let offer = state.lock().unwrap().offer.clone().unwrap_or_default();
                        let property = if request.target == targets {
                            connection
                                .change_property32(
                                    PropMode::REPLACE,
                                    request.requestor,
                                    request.property,
                                    AtomEnum::ATOM,
                                    &[targets, utf8],
                                )
                                .unwrap();
                            request.property
                        } else if request.target == utf8 {
                            connection
                                .change_property8(PropMode::REPLACE, request.requestor, request.property, utf8, &offer)
                                .unwrap();
                            request.property
                        } else {
                            x11rb::NONE
                        };
                        connection
                            .send_event(
                                false,
                                request.requestor,
                                EventMask::NO_EVENT,
                                SelectionNotifyEvent {
                                    response_type: SELECTION_NOTIFY_EVENT,
                                    sequence: 0,
                                    time: request.time,
                                    requestor: request.requestor,
                                    selection: request.selection,
                                    target: request.target,
                                    property,
                                },
                            )
                            .unwrap();
                        connection.flush().unwrap();
                    }
                    _ => {}
                }
            }
        });
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.connection.destroy_window(self.window);
        let _ = self.connection.sync();
    }
}

pub fn mapped_titles() -> Vec<String> {
    display();
    let (connection, screen) = x11rb::connect(None).unwrap();
    let root = connection.setup().roots[screen].root;
    let name = atom(&connection, "_NET_WM_NAME");
    let utf8 = atom(&connection, "UTF8_STRING");
    connection
        .query_tree(root)
        .unwrap()
        .reply()
        .unwrap()
        .children
        .into_iter()
        .filter(|window| {
            connection
                .get_window_attributes(*window)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .is_some_and(|attributes| attributes.map_state == x11rb::protocol::xproto::MapState::VIEWABLE)
        })
        .filter_map(|window| {
            let title = connection
                .get_property(false, window, name, utf8, 0, 1024)
                .ok()?
                .reply()
                .ok()?;
            Some(String::from_utf8_lossy(&title.value).into_owned())
        })
        .collect()
}

pub fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new().unwrap().get_text().ok()
}

pub struct Copier(arboard::Clipboard);

impl Copier {
    pub fn new() -> Copier {
        Copier(arboard::Clipboard::new().unwrap())
    }

    pub fn copy(&mut self, text: &str) {
        self.0.set_text(text.to_string()).unwrap();
    }
}

pub fn eventually(what: &str, ready: impl FnMut() -> bool) {
    wait_for(what, ready)
}
