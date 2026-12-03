#[cfg(windows)]
mod com;

pub mod capture;
pub mod focus;
pub mod keys;
pub mod sound;
pub mod typing;

/// True in a Wayland session, where an app can neither watch global key
/// state nor send keystrokes to other apps.
pub fn is_wayland() -> bool {
    cfg!(target_os = "linux")
        && std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind.eq_ignore_ascii_case("wayland"))
}
