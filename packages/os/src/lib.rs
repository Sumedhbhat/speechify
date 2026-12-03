#[cfg(windows)]
mod com;

pub mod capture;
pub mod focus;
pub mod keys;
pub mod sound;
pub mod typing;

pub fn is_wayland() -> bool {
    cfg!(target_os = "linux")
        && std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind.eq_ignore_ascii_case("wayland"))
}
