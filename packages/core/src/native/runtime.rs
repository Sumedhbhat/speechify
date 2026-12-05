use super::api::{check_abi, Api};
use super::ffi::BackendInit;
use super::status::check;
use super::strings::c_string;
use crate::Result;
use libloading::Library;
use std::path::Path;
use std::sync::OnceLock;

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) const MASK_CPU: u32 = 1;
pub(super) const MASK_ALL: u32 = u32::MAX;

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) struct Runtime {
    pub(super) api: Api,
    pub(super) mask: u32,
    // Keeps the function pointers valid for the life of the process.
    _library: Library,
}

// The runtime is only reached through `Engine`, which is used from one
// thread at a time; the library itself is thread-safe per session.
unsafe impl Send for Runtime {}
unsafe impl Sync for Runtime {}

pub(super) static RUNTIME: OnceLock<std::result::Result<Runtime, String>> = OnceLock::new();

#[cfg(target_os = "windows")]
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) const LIBRARY: &str = "transcribe.dll";
#[cfg(target_os = "macos")]
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) const LIBRARY: &str = "libtranscribe.dylib";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) const LIBRARY: &str = "libtranscribe.so";

#[cfg_attr(feature = "fakes", allow(clippy::missing_safety_doc))]
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) unsafe fn load_runtime(dir: &Path, mask: u32) -> Result<Runtime> {
    let path = dir.join(LIBRARY);
    if !path.exists() {
        return Err(format!(
            "The speech runtime is not installed (looked for {})",
            path.display()
        ));
    }
    #[cfg(windows)]
    let library = {
        use libloading::os::windows::{
            Library as WindowsLibrary, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
        };
        // The ggml DLLs sit next to transcribe.dll and must be found from there.
        let full = path
            .canonicalize()
            .map_err(|e| format!("The speech runtime could not be opened: {e}"))?;
        WindowsLibrary::load_with_flags(
            full,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        )
        .map(Library::from)
        .map_err(|e| format!("The speech runtime could not be opened: {e}"))?
    };
    #[cfg(not(windows))]
    let library = Library::new(&path).map_err(|e| format!("The speech runtime could not be opened: {e}"))?;
    let api = Api::load(&library)?;
    check_abi(&api)?;
    Ok(Runtime {
        api,
        mask,
        _library: library,
    })
}

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn runtime<'a>(cache: &'a OnceLock<Result<Runtime>>, dir: &Path, mask: u32) -> Result<&'a Runtime> {
    if let Some(loaded) = cache.get() {
        return loaded.as_ref().map_err(Clone::clone);
    }
    // Loading and checking the ABI has no backend side effects. Only failures
    // after calling init_backends must be cached: its process-wide state is fixed.
    let loaded = unsafe { load_runtime(dir, mask)? };
    cache
        .get_or_init(|| unsafe { init_backends(loaded, dir) })
        .as_ref()
        .map_err(Clone::clone)
}

unsafe fn init_backends(runtime: Runtime, dir: &Path) -> Result<Runtime> {
    let api = &runtime.api;
    let mut init: BackendInit = std::mem::zeroed();
    (api.transcribe_backend_init_params_init)(&mut init);
    let artifacts = c_string(&dir.to_string_lossy());
    init.artifact_dir = artifacts.as_ptr();
    init.allowed_backends = runtime.mask;
    check((api.transcribe_init_backends_ex)(&init))?;
    Ok(runtime)
}

#[cfg(feature = "fakes")]
impl Runtime {
    pub fn mask(&self) -> u32 {
        self.mask
    }
}
