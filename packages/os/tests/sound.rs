#![cfg(target_os = "linux")]

mod support;

use speechify_os::sound;
use std::path::PathBuf;
use std::process::Command;

fn tools() -> PathBuf {
    let dir = support::root().join("tools");
    if !dir.exists() {
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("wpctl");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nroot={}\necho \"$*\" >> \"$root/wpctl.log\"\nmode=$(cat \"$root/wpctl-mode\")\n\
                 case \"$1:$mode\" in\n\
                 get-volume:unmuted|get-volume:fixed) echo 'Volume: 0.40' ;;\n\
                 get-volume:muted) echo 'Volume: 0.40 [MUTED]' ;;\n\
                 get-volume:garbled) echo 'Volume: loud' ;;\n\
                 get-volume:odd) echo 'Volume: 0.40 [MUTED] [LOUD]' ;;\n\
                 set-mute:unmuted|set-mute:muted) ;;\n\
                 *) exit 1 ;;\n\
                 esac\n",
                support::root().display()
            ),
        )
        .unwrap();
        Command::new("chmod").arg("+x").arg(&script).status().unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        std::env::set_var("PATH", format!("{}:{path}", dir.display()));
    }
    dir
}

fn pipewire(mode: &str) {
    tools();
    std::fs::write(support::root().join("wpctl-mode"), mode).unwrap();
    let _ = std::fs::remove_file(support::root().join("wpctl.log"));
}

fn pipewire_calls() -> Vec<String> {
    std::fs::read_to_string(support::root().join("wpctl.log"))
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with("set-mute"))
        .map(String::from)
        .collect()
}

fn pulse_muted() -> bool {
    let output = Command::new("pactl")
        .args(["get-sink-mute", "@DEFAULT_SINK@"])
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(output.status.success(), "pactl could not read the sink");
    match String::from_utf8_lossy(&output.stdout).trim() {
        "Mute: yes" => true,
        "Mute: no" => false,
        other => panic!("pactl answered {other:?}"),
    }
}

fn set_pulse_muted(muted: bool) {
    let status = Command::new("pactl")
        .args(["set-sink-mute", "@DEFAULT_SINK@", if muted { "1" } else { "0" }])
        .status()
        .unwrap();
    assert!(status.success(), "pactl could not set the sink");
}

fn on_own_thread(steps: impl FnOnce() + Send + 'static) {
    std::thread::spawn(steps).join().unwrap();
}

#[test]
fn pipewire_output_is_muted_once_and_restored() {
    let _serial = support::serial();
    support::sound();
    pipewire("unmuted");
    on_own_thread(|| {
        sound::mute(true);
        sound::mute(true);
        assert_eq!(pipewire_calls(), vec!["set-mute @DEFAULT_AUDIO_SINK@ 1"]);
        sound::mute(false);
        sound::mute(false);
        assert_eq!(
            pipewire_calls(),
            vec!["set-mute @DEFAULT_AUDIO_SINK@ 1", "set-mute @DEFAULT_AUDIO_SINK@ 0"]
        );
    });
    pipewire("muted");
    on_own_thread(|| {
        sound::mute(true);
        sound::mute(false);
        assert_eq!(
            pipewire_calls(),
            vec!["set-mute @DEFAULT_AUDIO_SINK@ 1", "set-mute @DEFAULT_AUDIO_SINK@ 1"]
        );
    });
    assert!(!pulse_muted());
}

#[test]
fn pulseaudio_is_used_when_pipewire_cannot_answer_or_mute() {
    let _serial = support::serial();
    support::sound();
    for mode in ["absent", "garbled", "odd", "fixed"] {
        pipewire(mode);
        set_pulse_muted(false);
        on_own_thread(|| {
            sound::mute(true);
            assert!(pulse_muted());
            sound::mute(false);
            assert!(!pulse_muted());
        });
        assert!(pipewire_calls().len() <= 1, "{mode}");
    }
    pipewire("absent");
    set_pulse_muted(true);
    on_own_thread(|| {
        sound::mute(true);
        assert!(pulse_muted());
        sound::mute(false);
        assert!(pulse_muted());
    });
    set_pulse_muted(false);
}

#[test]
fn nothing_changes_without_a_sound_server() {
    let _serial = support::serial();
    support::sound();
    pipewire("absent");
    let server = std::env::var("PULSE_SERVER").unwrap();
    std::env::set_var("PULSE_SERVER", "unix:/nonexistent/socket");
    on_own_thread(|| {
        sound::mute(true);
        sound::mute(false);
    });
    std::env::set_var("PULSE_SERVER", server);
    assert!(!pulse_muted());
    assert!(pipewire_calls().is_empty());
}

#[test]
fn an_unexpected_pulseaudio_answer_leaves_sound_alone() {
    let _serial = support::serial();
    support::sound();
    pipewire("absent");
    let fake = support::root().join("odd-pactl");
    std::fs::create_dir_all(&fake).unwrap();
    let script = fake.join("pactl");
    std::fs::write(
        &script,
        "#!/bin/sh\necho \"$*\" >> \"$(dirname \"$0\")/calls\"\necho 'Mute: perhaps'\n",
    )
    .unwrap();
    Command::new("chmod").arg("+x").arg(&script).status().unwrap();
    let path = std::env::var("PATH").unwrap();
    std::env::set_var("PATH", format!("{}:{path}", fake.display()));
    on_own_thread(|| {
        sound::mute(true);
        sound::mute(false);
    });
    std::env::set_var("PATH", path);
    assert_eq!(
        std::fs::read_to_string(fake.join("calls")).unwrap(),
        "get-sink-mute @DEFAULT_SINK@\n"
    );
    assert!(!pulse_muted());
}
