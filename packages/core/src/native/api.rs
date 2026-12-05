use super::ffi::{
    BackendInit, Capabilities, DeviceInfo, LoadParams, RunParams, SessionParams, StreamParams, StreamText, Token,
    VadParams, VadResult, VadSegment, VadSessionParams, SPARE_BYTES,
};
use crate::Result;
use libloading::Library;
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

macro_rules! api {
    ($($name:ident: $signature:ty),* $(,)?) => {
        pub(super) struct Api { $(pub(super) $name: $signature),* }
        impl Api {
            pub(super) unsafe fn load(library: &Library) -> Result<Api> {
                Ok(Api { $($name: *library.get::<$signature>(concat!(stringify!($name), "\0").as_bytes())
                    .map_err(|_| format!("The speech runtime is missing {}; reinstall Speechify", stringify!($name)))?),* })
            }
        }
    };
}

api! {
    transcribe_abi_struct_size: unsafe extern "C" fn(i32) -> usize,
    transcribe_backend_init_params_init: unsafe extern "C" fn(*mut BackendInit),
    transcribe_init_backends_ex: unsafe extern "C" fn(*const BackendInit) -> i32,
    transcribe_model_load_params_init: unsafe extern "C" fn(*mut LoadParams),
    transcribe_model_load_file: unsafe extern "C" fn(*const c_char, *const LoadParams, *mut *mut c_void) -> i32,
    transcribe_session_params_init: unsafe extern "C" fn(*mut SessionParams),
    transcribe_session_init: unsafe extern "C" fn(*mut c_void, *const SessionParams, *mut *mut c_void) -> i32,
    transcribe_capabilities_init: unsafe extern "C" fn(*mut Capabilities),
    transcribe_model_get_capabilities: unsafe extern "C" fn(*mut c_void, *mut Capabilities) -> i32,
    transcribe_model_device: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    transcribe_device_info_init: unsafe extern "C" fn(*mut DeviceInfo),
    transcribe_device_get_info: unsafe extern "C" fn(*mut c_void, *mut DeviceInfo) -> i32,
    transcribe_run_params_init: unsafe extern "C" fn(*mut RunParams),
    transcribe_model_supports: unsafe extern "C" fn(*mut c_void, i32) -> bool,
    transcribe_run: unsafe extern "C" fn(*mut c_void, *const f32, i32, *const RunParams) -> i32,
    transcribe_set_abort_callback: unsafe extern "C" fn(*mut c_void, Option<Stopped>, *mut c_void),
    transcribe_full_text: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    transcribe_session_free: unsafe extern "C" fn(*mut c_void),
    transcribe_model_free: unsafe extern "C" fn(*mut c_void),
    transcribe_model_roles: unsafe extern "C" fn(*mut c_void) -> u32,
    transcribe_vad_session_params_init: unsafe extern "C" fn(*mut VadSessionParams),
    transcribe_vad_session_init: unsafe extern "C" fn(*mut c_void, *const VadSessionParams, *mut *mut c_void) -> i32,
    transcribe_vad_params_init: unsafe extern "C" fn(*mut VadParams),
    transcribe_vad_result_init: unsafe extern "C" fn(*mut VadResult),
    transcribe_vad_segment_init: unsafe extern "C" fn(*mut VadSegment),
    transcribe_vad_run: unsafe extern "C" fn(*mut c_void, *const f32, i32, *const VadParams) -> i32,
    transcribe_vad_get_result: unsafe extern "C" fn(*mut c_void, *mut VadResult) -> i32,
    transcribe_vad_get_segment: unsafe extern "C" fn(*mut c_void, i32, *mut VadSegment) -> i32,
    transcribe_vad_session_free: unsafe extern "C" fn(*mut c_void),
    transcribe_n_tokens: unsafe extern "C" fn(*mut c_void) -> i32,
    transcribe_token_init: unsafe extern "C" fn(*mut Token),
    transcribe_get_token: unsafe extern "C" fn(*mut c_void, i32, *mut Token) -> i32,
    transcribe_device_count: unsafe extern "C" fn() -> i32,
    transcribe_stream_params_init: unsafe extern "C" fn(*mut StreamParams),
    transcribe_stream_begin: unsafe extern "C" fn(*mut c_void, *const RunParams, *const StreamParams) -> i32,
    transcribe_stream_feed: unsafe extern "C" fn(*mut c_void, *const f32, i32, *mut c_void) -> i32,
    transcribe_stream_finalize: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32,
    transcribe_stream_reset: unsafe extern "C" fn(*mut c_void),
    transcribe_stream_text_init: unsafe extern "C" fn(*mut StreamText),
    transcribe_stream_get_text: unsafe extern "C" fn(*mut c_void, *mut StreamText) -> i32,
    transcribe_was_truncated: unsafe extern "C" fn(*mut c_void) -> bool,
    transcribe_device_get: unsafe extern "C" fn(i32) -> *mut c_void,
}

pub(super) type Stopped = unsafe extern "C" fn(*mut c_void) -> bool;

pub(super) unsafe extern "C" fn stopped(flag: *mut c_void) -> bool {
    (*(flag as *const AtomicBool)).load(Ordering::SeqCst)
}

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn abi_size_is_supported(actual: usize, reserved: usize) -> bool {
    actual <= reserved && actual + SPARE_BYTES >= reserved
}

pub(super) unsafe fn check_abi(api: &Api) -> Result<()> {
    // (index in transcribe_abi_struct, bytes this file relies on, bytes reserved)
    let sizes = [
        (0, std::mem::size_of::<LoadParams>()),
        (1, std::mem::size_of::<SessionParams>()),
        (2, std::mem::size_of::<RunParams>()),
        (8, std::mem::size_of::<Token>()),
        (4, std::mem::size_of::<Capabilities>()),
        (13, std::mem::size_of::<DeviceInfo>()),
        (15, std::mem::size_of::<BackendInit>()),
        (25, std::mem::size_of::<VadSessionParams>()),
        (26, std::mem::size_of::<VadParams>()),
        (27, std::mem::size_of::<VadResult>()),
        (28, std::mem::size_of::<VadSegment>()),
        (3, std::mem::size_of::<StreamParams>()),
        (10, std::mem::size_of::<StreamText>()),
    ];
    let fits = sizes
        .iter()
        .all(|(which, reserved)| abi_size_is_supported((api.transcribe_abi_struct_size)(*which), *reserved));
    fits.then_some(())
        .ok_or_else(|| "The speech runtime does not match this version of Speechify; reinstall it".into())
}
