use super::status::explain;
use crate::catalog::{Device, DeviceClass};
use crate::Result;
use std::path::Path;
use std::sync::OnceLock;
use transcribe_cpp::{init_backends_with, Backend, BackendMask, DeviceType};

/// Virtual machines expose a fake Metal device that produces garbage.
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn trusted(device: &str) -> bool {
    !device.to_lowercase().contains("paravirtual")
}

// Registration is process-wide. In CPU mode never initialise a faulty GPU driver.
fn register(requested: BackendMask) -> Result<BackendMask> {
    static REGISTERED: OnceLock<Result<BackendMask>> = OnceLock::new();
    REGISTERED
        .get_or_init(|| {
            // The Windows installer delay-loads Vulkan. Avoid calling into a
            // missing loader, even during device discovery or automatic selection.
            #[cfg(all(target_os = "windows", feature = "vulkan"))]
            let mask = if std::env::var_os("SystemRoot")
                .is_some_and(|root| Path::new(&root).join("System32/vulkan-1.dll").is_file())
            {
                requested
            } else {
                BackendMask::CPU
            };
            #[cfg(not(all(target_os = "windows", feature = "vulkan")))]
            let mask = requested;
            init_backends_with(None::<&Path>, mask).map_err(explain)?;
            Ok(requested)
        })
        .clone()
}

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn backend(device: &str) -> Backend {
    match device {
        "cpu" => Backend::Cpu,
        "metal" => Backend::Metal,
        "vulkan" => Backend::Vulkan,
        "cuda" => Backend::Cuda,
        _ => Backend::Auto,
    }
}

pub(super) fn prepare(device: &str) -> Result<()> {
    let cpu = device == "cpu";
    let registered = register(if cpu { BackendMask::CPU } else { BackendMask::ALL })?;
    check_device(device, registered)
}

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn check_device(device: &str, registered: BackendMask) -> Result<()> {
    if device != "cpu" && registered == BackendMask::CPU {
        return Err("Restart Speechify to switch from CPU to the graphics card".into());
    }
    Ok(())
}

impl From<DeviceType> for DeviceClass {
    fn from(kind: DeviceType) -> Self {
        match kind {
            DeviceType::Cpu => Self::Cpu,
            DeviceType::Gpu => Self::Gpu,
            DeviceType::Igpu => Self::IntegratedGpu,
            DeviceType::Accel | DeviceType::Unknown => Self::Other,
        }
    }
}

pub fn devices() -> Result<Vec<Device>> {
    register(BackendMask::ALL)?;
    Ok(transcribe_cpp::devices()
        .into_iter()
        .map(|device| Device {
            name: device.description,
            kind: device.kind,
            memory_mb: device.memory_total / (1 << 20),
            class: device.device_type.into(),
        })
        .collect())
}
