//! On-device recognition through the transcribe.cpp runtime.
//!
//! The runtime is a prebuilt library (see scripts/fetch-native.py) loaded at
//! run time, so the app needs no C++ toolchain to build and one binary can
//! use CPU, Vulkan, Metal or CUDA depending on the machine.

mod api;
mod detector;
mod devices;
mod engine;
mod ffi;
mod recognizer;
mod runtime;
mod status;
mod stream;
mod strings;
mod words;

pub use detector::{Detection, Detector, DETECTOR_FILE};
pub use devices::devices;
pub use engine::Engine;

#[cfg(feature = "fakes")]
pub use api::abi_size_is_supported;
#[cfg(feature = "fakes")]
pub use devices::trusted;
#[cfg(feature = "fakes")]
pub use ffi::SPARE_BYTES;
#[cfg(feature = "fakes")]
pub use runtime::{load_runtime, runtime, Runtime, LIBRARY, MASK_CPU};
#[cfg(feature = "fakes")]
pub use status::check;
#[cfg(feature = "fakes")]
pub use strings::{c_string, read_c_string_lossy, read_utf8_lossy};
#[cfg(feature = "fakes")]
pub use words::group;
