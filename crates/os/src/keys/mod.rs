#[cfg(not(target_os = "linux"))]
mod hook;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(not(target_os = "linux"))]
pub use hook::listen;
#[cfg(target_os = "linux")]
pub use x11::listen;
