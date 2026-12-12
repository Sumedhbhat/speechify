#[cfg(not(any(windows, target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(windows))]
mod parse;
#[cfg(windows)]
mod windows;

#[cfg(not(any(windows, target_os = "macos")))]
use self::linux as platform;
#[cfg(target_os = "macos")]
use self::macos as platform;
#[cfg(windows)]
use self::windows as platform;

pub fn mute(on: bool) {
    platform::mute(on);
}
