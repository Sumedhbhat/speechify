use std::ffi::{c_char, c_void};

// The structs below mirror transcribe.h 0.4.1. Each ends in spare space:
// the library's `*_init` writes its own `struct_size` and defaults, so a
// newer runtime with extra trailing fields still fits. `check_abi` verifies
// at load time that the fields used here exist and the spare room suffices.
pub(super) type Spare = [u64; 8];

#[repr(C)]
pub(super) struct BackendInit {
    pub(super) struct_size: u64,
    pub(super) artifact_dir: *const c_char,
    pub(super) allowed_backends: u32,
    pub(super) spare: Spare,
}

#[repr(C)]
pub(super) struct DeviceInfo {
    pub(super) struct_size: u64,
    pub(super) name: *const c_char,
    pub(super) description: *const c_char,
    pub(super) kind: *const c_char,
    pub(super) device_id: *const c_char,
    pub(super) memory_total: u64,
    pub(super) memory_free: u64,
    pub(super) device_type: i32,
    pub(super) spare: Spare,
}

#[repr(C)]
pub(super) struct LoadParams {
    pub(super) struct_size: u64,
    pub(super) backend: i32,
    pub(super) device: *mut c_void,
    pub(super) no_mmap: bool,
    pub(super) spare: Spare,
}

#[repr(C)]
pub(super) struct SessionParams {
    pub(super) struct_size: u64,
    pub(super) n_threads: i32,
    pub(super) kv_type: i32,
    pub(super) n_ctx: i32,
    pub(super) spare: Spare,
}

#[repr(C)]
pub(super) struct RunParams {
    pub(super) struct_size: u64,
    pub(super) task: i32,
    pub(super) timestamps: i32,
    pub(super) pnc: i32,
    pub(super) itn: i32,
    pub(super) diarize: i32,
    pub(super) language: *const c_char,
    pub(super) target_language: *const c_char,
    pub(super) keep_special_tags: bool,
    pub(super) family: *const c_void,
    pub(super) spec_k_drafts: i32,
    pub(super) vocabulary: *const *const c_char,
    pub(super) n_vocabulary: i32,
    pub(super) prompt: *const c_char,
    pub(super) prefix: *const c_char,
    pub(super) spare: Spare,
}

#[repr(C)]
pub(super) struct Capabilities {
    pub(super) struct_size: u64,
    pub(super) native_sample_rate: i32,
    pub(super) n_languages: i32,
    pub(super) languages: *const *const c_char,
    pub(super) max_timestamp_kind: i32,
    pub(super) supports_language_detect: bool,
    pub(super) supports_translate: bool,
    pub(super) supports_streaming: bool,
    pub(super) supports_spec_decode: bool,
    pub(super) max_audio_ms: i64,
    pub(super) n_translate_target_languages: i32,
    pub(super) translate_target_languages: *const *const c_char,
    pub(super) spare: Spare,
}

// Streaming, from transcribe.h 0.4.1.
#[repr(C)]
pub(super) struct StreamParams {
    pub(super) struct_size: u64,
    pub(super) family: *const c_void,
    pub(super) commit_policy: i32,
    pub(super) stable_prefix_agreement_n: u32,
    pub(super) spare: Spare,
}

#[repr(C)]
pub(super) struct StreamText {
    pub(super) struct_size: u64,
    pub(super) full_text: *const c_char,
    pub(super) full_text_bytes: u64,
    pub(super) committed_text: *const c_char,
    pub(super) committed_text_bytes: u64,
    pub(super) tentative_text: *const c_char,
    pub(super) tentative_text_bytes: u64,
    pub(super) raw_tentative_start_bytes: u64,
    pub(super) spare: Spare,
}

// The voice detector's structs, from transcribe/vad.h 0.4.1.
#[repr(C)]
pub(super) struct Token {
    pub(super) struct_size: u64,
    pub(super) id: i32,
    pub(super) p: f32,
    pub(super) t0_ms: i64,
    pub(super) t1_ms: i64,
    pub(super) seg_index: i32,
    pub(super) word_index: i32,
    pub(super) text: *const c_char,
    pub(super) spare: Spare,
}

#[repr(C)]
pub(super) struct VadSessionParams {
    pub(super) struct_size: u64,
    pub(super) n_threads: i32,
    pub(super) spare: Spare,
}

#[repr(C)]
pub(super) struct VadParams {
    pub(super) struct_size: u64,
    pub(super) threshold: f64,
    pub(super) neg_threshold: f64,
    pub(super) min_speech_ms: i32,
    pub(super) min_silence_ms: i32,
    pub(super) speech_pad_ms: i32,
    pub(super) max_speech_ms: i32,
    pub(super) spare: Spare,
}

#[repr(C)]
pub(super) struct VadResult {
    pub(super) struct_size: u64,
    pub(super) n_probs: i32,
    pub(super) first_frame: i64,
    pub(super) n_segments: i32,
    pub(super) spare: Spare,
}

#[repr(C)]
pub(super) struct VadSegment {
    pub(super) struct_size: u64,
    pub(super) start_sample: i64,
    pub(super) end_sample: i64,
    pub(super) spare: Spare,
}

pub(super) const ROLE_VAD: u32 = 1 << 3;
pub(super) const FEATURE_PNC: i32 = 4;
pub(super) const FEATURE_VOCABULARY: i32 = 7;
pub(super) const FEATURE_CONTEXT_PROMPT: i32 = 8;
pub(super) const PNC_ON: i32 = 2;
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) const SPARE_BYTES: usize = std::mem::size_of::<Spare>();
