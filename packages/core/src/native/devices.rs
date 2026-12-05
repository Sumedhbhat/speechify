use super::ffi::DeviceInfo;
use super::runtime::{runtime, MASK_ALL, RUNTIME};
use super::strings::read_c_string_lossy;
use crate::Result;
use std::path::Path;

/// Virtual machines expose a fake Metal device that produces garbage.
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn trusted(device: &str) -> bool {
    !device.to_lowercase().contains("paravirtual")
}

/// Every compute device the runtime can place a model on. Registers the
/// GPU backends, so call it before anything has opened a model on the CPU.
pub fn devices(runtime_dir: &Path) -> Result<Vec<crate::catalog::Device>> {
    let runtime = runtime(&RUNTIME, runtime_dir, MASK_ALL)?;
    let api = &runtime.api;
    let count = unsafe { (api.transcribe_device_count)() }.max(0);
    let listed = (0..count).map(|index| unsafe {
        let device = (api.transcribe_device_get)(index);
        let mut info: DeviceInfo = std::mem::zeroed();
        (api.transcribe_device_info_init)(&mut info);
        let _ = !device.is_null() && (api.transcribe_device_get_info)(device, &mut info) == 0;
        crate::catalog::Device {
            name: read_c_string_lossy(info.description),
            kind: read_c_string_lossy(info.kind),
            memory_mb: info.memory_total / (1 << 20),
            class: crate::catalog::DeviceClass::from_code(info.device_type),
        }
    });
    Ok(listed.collect())
}
