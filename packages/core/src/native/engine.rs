use super::detector::Detector;
use super::devices::trusted;
use super::ffi::{Capabilities, DeviceInfo, LoadParams, SessionParams, Token, FEATURE_VOCABULARY};
use super::runtime::{runtime, Runtime, MASK_ALL, MASK_CPU, RUNTIME};
use super::status::check;
use super::strings::{c_string, read_c_string_lossy};
use super::words::group;
use crate::Result;
use std::ffi::{c_void, CStr};
use std::path::Path;
use std::ptr;

pub struct Engine {
    pub(super) runtime: &'static Runtime,
    pub(super) model: *mut c_void,
    pub(super) session: *mut c_void,
    pub(super) name: String,
    pub(super) device: String,
    pub(super) max_samples: usize,
    pub(super) languages: Vec<String>,
    pub(super) detector: Option<Detector>,
    pub(super) heard: Vec<crate::asr::Heard>,
    pub(super) streams: bool,
    pub(super) streaming: bool,
}

// An engine is owned by one worker thread at a time.
unsafe impl Send for Engine {}

impl Engine {
    pub fn open(runtime_dir: &Path, model: &Path, device: &str) -> Result<Engine> {
        Self::open_if(runtime_dir, model, device, trusted)
    }

    #[cfg_attr(feature = "fakes", visibility::make(pub))]
    fn open_if(runtime_dir: &Path, model: &Path, device: &str, usable: fn(&str) -> bool) -> Result<Engine> {
        let cpu_only = device == "cpu";
        let runtime = runtime(&RUNTIME, runtime_dir, if cpu_only { MASK_CPU } else { MASK_ALL })?;
        if !cpu_only && runtime.mask == MASK_CPU {
            // GPU backends were never registered in this process and cannot be added now.
            return Err("Restart Speechify to switch from CPU to the graphics card".into());
        }
        // TRANSCRIBE_BACKEND_* codes; anything else lets the runtime choose.
        const BACKENDS: &[(&str, i32)] = &[("cpu", 1), ("metal", 2), ("vulkan", 3), ("cuda", 5)];
        let backend = BACKENDS
            .iter()
            .find(|(name, _)| *name == device)
            .map_or(0, |(_, code)| *code);
        let engine = unsafe { Self::load(runtime, model, backend)? };
        if usable(&engine.device) {
            return Ok(engine);
        }
        drop(engine);
        unsafe { Self::load(runtime, model, 1) }
    }

    unsafe fn load(runtime: &'static Runtime, model_path: &Path, backend: i32) -> Result<Engine> {
        let api = &runtime.api;
        let mut params: LoadParams = std::mem::zeroed();
        (api.transcribe_model_load_params_init)(&mut params);
        params.backend = backend;
        let path = c_string(&model_path.to_string_lossy());
        let mut model = ptr::null_mut();
        check((api.transcribe_model_load_file)(path.as_ptr(), &params, &mut model))?;
        let name = model_path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut engine = Engine {
            runtime,
            model,
            session: ptr::null_mut(),
            name,
            device: "cpu".into(),
            max_samples: 0,
            languages: vec![],
            detector: None,
            heard: vec![],
            streams: false,
            streaming: false,
        };

        let mut session: SessionParams = std::mem::zeroed();
        (api.transcribe_session_params_init)(&mut session);
        // More threads than physical cores slows CPU inference down.
        session.n_threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8) as i32;
        check((api.transcribe_session_init)(
            engine.model,
            &session,
            &mut engine.session,
        ))?;

        let mut caps: Capabilities = std::mem::zeroed();
        (api.transcribe_capabilities_init)(&mut caps);
        check((api.transcribe_model_get_capabilities)(engine.model, &mut caps))?;
        let limit_ms = if caps.max_audio_ms > 0 { caps.max_audio_ms } else { 600_000 };
        engine.max_samples = limit_ms as usize * 16;
        engine.streams = caps.supports_streaming;
        let languages = if caps.languages.is_null() { 0 } else { caps.n_languages.max(0) as usize };
        for i in 0..languages {
            let code = CStr::from_ptr(*caps.languages.add(i));
            engine.languages.push(code.to_string_lossy().into_owned());
        }

        let device = (api.transcribe_model_device)(engine.model);
        let mut info: DeviceInfo = std::mem::zeroed();
        (api.transcribe_device_info_init)(&mut info);
        // A failed query leaves the text fields null, which read as empty.
        let _ = !device.is_null() && (api.transcribe_device_get_info)(device, &mut info) == 0;
        let label = format!(
            "{} {}",
            read_c_string_lossy(info.kind),
            read_c_string_lossy(info.description)
        );
        engine.device = Some(label.trim())
            .filter(|label| !label.is_empty())
            .unwrap_or("cpu")
            .to_string();
        Ok(engine)
    }

    pub fn supports_vocabulary(&self) -> bool {
        unsafe { (self.runtime.api.transcribe_model_supports)(self.model, FEATURE_VOCABULARY) }
    }

    pub(super) unsafe fn words(&self) -> Vec<crate::asr::Heard> {
        let api = &self.runtime.api;
        let pieces = (0..(api.transcribe_n_tokens)(self.session).max(0)).map(|index| {
            let mut token: Token = std::mem::zeroed();
            (api.transcribe_token_init)(&mut token);
            let _ = (api.transcribe_get_token)(self.session, index, &mut token);
            (read_c_string_lossy(token.text), token.p)
        });
        group(pieces)
    }

    pub fn with_detector(mut self, detector: Detector) -> Engine {
        self.detector = Some(detector);
        self
    }

    /// Whether the model knows `language`; an empty one means "any".
    pub(super) fn knows(&self, language: &str) -> bool {
        language.is_empty() || self.languages.is_empty() || self.languages.iter().any(|known| known == language)
    }

    pub fn device(&self) -> &str {
        &self.device
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            if !self.session.is_null() {
                (self.runtime.api.transcribe_session_free)(self.session);
            }
            (self.runtime.api.transcribe_model_free)(self.model);
        }
    }
}

#[cfg(feature = "fakes")]
impl Engine {
    pub fn languages_mut(&mut self) -> &mut Vec<String> {
        &mut self.languages
    }
}
