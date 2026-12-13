mod detector;
mod devices;
mod engine;
mod recognizer;
mod status;
mod stream;
mod words;

pub use detector::{Detection, Detector, DETECTOR_FILE};
pub use devices::devices;
pub use engine::Engine;

#[cfg(feature = "fakes")]
pub use devices::{backend, check_device, trusted};
#[cfg(feature = "fakes")]
pub use status::explain;
#[cfg(feature = "fakes")]
pub use stream::complete;
#[cfg(feature = "fakes")]
pub use words::group;
