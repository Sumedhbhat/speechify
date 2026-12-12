#![cfg(target_os = "linux")]

mod support;

use serde_json::Value;
use speechify_core::settings::{Retention, Settings};
use speechify_core::store::{Dictation, Store};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;
use support::desk;
use support::panel::Panel;

const BINARY: &str = env!("CARGO_BIN_EXE_speechify");

struct Session {
    root: PathBuf,
    envs: Vec<(String, String)>,
    panel: Panel,
}

impl Session {
    fn start(name: &str) -> Session {
        desk::display();
        desk::sound();
        let root = desk::root().join(name);
        let mut envs: Vec<(String, String)> = [
            "DISPLAY",
            "PULSE_SERVER",
            "ALSA_CONFIG_PATH",
            "ALSA_PLUGIN_DIR",
            "LD_LIBRARY_PATH",
            "SPEECHIFY_NATIVE_DIR",
        ]
        .iter()
        .filter_map(|name| std::env::var(name).ok().map(|value| (name.to_string(), value)))
        .collect();
        for (name, folder) in [
            ("HOME", "home"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_CACHE_HOME", "cache"),
            ("XDG_RUNTIME_DIR", "runtime"),
        ] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
            envs.push((name.into(), root.join(folder).display().to_string()));
        }
        let tools = root.join("tools");
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::write(
            tools.join("wpctl"),
            format!(
                "#!/bin/sh\necho \"$*\" >> {}\ncase \"$1\" in get-volume) echo 'Volume: 0.40' ;; esac\n",
                root.join("wpctl.log").display()
            ),
        )
        .unwrap();
        Command::new("chmod")
            .arg("+x")
            .arg(tools.join("wpctl"))
            .status()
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
        let address = desk::first_line(
            "dbus-daemon",
            &[
                format!("--config-file={}", root.join("bus.conf").display()),
                "--nofork".into(),
                "--print-address=1".into(),
            ],
        );
        envs.extend([
            ("DBUS_SESSION_BUS_ADDRESS".into(), address.clone()),
            ("GDK_BACKEND".into(), "x11".into()),
            ("NO_AT_BRIDGE".into(), "1".into()),
            ("XDG_SESSION_TYPE".into(), "x11".into()),
            ("HTTPS_PROXY".into(), "http://127.0.0.1:9".into()),
            ("NO_PROXY".into(), "127.0.0.1,localhost".into()),
            (
                "PATH".into(),
                format!("{}:{}", tools.display(), std::env::var("PATH").unwrap_or_default()),
            ),
        ]);
        Session {
            panel: Panel::start_on(&address),
            root,
            envs,
        }
    }

    fn data_dir(&self) -> PathBuf {
        self.root.join("data/org.sumedhbhat.speechify")
    }

    fn set(&mut self, name: &str, value: &str) {
        self.envs.retain(|(known, _)| known != name);
        self.envs.push((name.into(), value.into()));
    }

    fn unset(&mut self, name: &str) {
        self.envs.retain(|(known, _)| known != name);
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(BINARY);
        command
            .args(arguments)
            .env_clear()
            .envs(self.envs.iter().map(|(name, value)| (name, value)));
        if let Ok(profile) = std::env::var("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", profile);
        }
        command
    }

    fn launch(&self, arguments: &[&str]) -> Child {
        let child = self
            .command(arguments)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        self.panel.entries();
        child
    }

    fn quit(&self, child: Child) -> Output {
        self.panel.click("Quit Speechify");
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        output
    }

    fn diagnostics(&self) -> String {
        std::fs::read_to_string(self.data_dir().join("logs/diagnostics.log")).unwrap_or_default()
    }

    fn wpctl(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("wpctl.log"))
            .unwrap_or_default()
            .lines()
            .filter(|line| line.starts_with("set-mute"))
            .map(String::from)
            .collect()
    }
}

#[test]
fn the_version_is_printed() {
    let session = Session::start("version");
    let output = session.command(&["--version"]).output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("speechify {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn compute_devices_are_listed_by_a_child_process() {
    let session = Session::start("probe");
    let runtime = std::env::var("SPEECHIFY_NATIVE_DIR").expect("run scripts/fetch-test-fixtures.sh first");
    let output = session.command(&["--probe-devices", &runtime]).output().unwrap();
    assert!(output.status.success());
    let devices: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!devices.as_array().unwrap().is_empty());
}

fn bundled() -> PathBuf {
    Path::new(BINARY).parent().unwrap().join("resources")
}

struct Aside(PathBuf);

impl Aside {
    fn move_away(path: PathBuf) -> Aside {
        let aside = path.with_extension("aside");
        std::fs::rename(&path, &aside).unwrap();
        Aside(path)
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        std::fs::rename(self.0.with_extension("aside"), &self.0).unwrap();
    }
}

#[test]
fn a_foreground_start_in_a_wayland_session_opens_the_window() {
    let _serial = desk::serial();
    let _aside = Aside::move_away(bundled());
    let mut session = Session::start("wayland");
    session.set("XDG_SESSION_TYPE", "wayland");
    session.unset("SPEECHIFY_NATIVE_DIR");
    let mut child = session.launch(&[]);
    desk::eventually("the main window", || {
        desk::mapped_titles().contains(&"Speechify".to_string())
    });
    desk::eventually("the first start", || {
        session.diagnostics().contains("stage=keyboard.available no")
    });
    desk::eventually("the shortcut reader", || {
        session.diagnostics().contains("stage=keyboard.reader.open end")
    });
    std::thread::sleep(Duration::from_secs(7));
    assert!(child.try_wait().unwrap().is_none());
    session.quit(child);
    assert!(!desk::mapped_titles().contains(&"Speechify".to_string()));
}

#[test]
fn a_toggle_start_records_at_once_and_quitting_restores_sound() {
    let _serial = desk::serial();
    let session = Session::start("toggle");
    std::fs::create_dir_all(session.data_dir()).unwrap();
    let store = Store::open(&session.data_dir().join("speechify.db")).unwrap();
    store
        .save_settings(&Settings {
            mute_while_dictating: true,
            retention: Retention::Day,
            ..Settings::default()
        })
        .unwrap();
    store
        .add_dictation(&Dictation {
            created_at: 1_000_000,
            text: "Something said long ago".into(),
            app: "Notepad".into(),
            words: 4,
            ..Dictation::default()
        })
        .unwrap();
    drop(store);
    let logs = session.data_dir().join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("diagnostics.log"), "x".repeat(1024 * 1024 - 100) + "\n").unwrap();
    std::fs::write(logs.join("diagnostics.previous.log"), "an older log\n").unwrap();
    assert!(bundled().exists());
    let mut without_override = Session { ..session };
    without_override.unset("SPEECHIFY_NATIVE_DIR");
    let child = without_override.launch(&["--toggle"]);
    desk::eventually("muting", || !without_override.wpctl().is_empty());
    desk::eventually("recording", || {
        without_override.diagnostics().contains("stage=bar listening")
    });
    std::thread::sleep(Duration::from_millis(500));
    without_override.quit(child);
    assert_eq!(
        without_override.wpctl(),
        vec!["set-mute @DEFAULT_AUDIO_SINK@ 1", "set-mute @DEFAULT_AUDIO_SINK@ 0"]
    );
    let store = Store::open(&without_override.data_dir().join("speechify.db")).unwrap();
    assert!(store.last().is_none());
    let previous = std::fs::read_to_string(logs.join("diagnostics.previous.log")).unwrap();
    assert!(previous.starts_with("xxxx"));
}

#[test]
fn a_diagnostics_folder_that_cannot_be_created_is_reported() {
    let _serial = desk::serial();
    let session = Session::start("blocked-logs");
    std::fs::create_dir_all(session.data_dir()).unwrap();
    std::fs::write(session.data_dir().join("logs"), "not a folder").unwrap();
    let child = session.launch(&["--background"]);
    let output = session.quit(child);
    assert!(String::from_utf8_lossy(&output.stderr).contains("Could not start Speechify diagnostics"));
}
