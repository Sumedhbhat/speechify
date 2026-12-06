#[derive(Debug, Clone, PartialEq, Default)]
pub struct Composed {
    pub text: String,
    pub rewritten: bool,
    pub fixes: u32,
    pub press_enter: bool,
    pub rewrite_ms: u32,
    pub fallback: Option<String>,
    pub fired: Vec<(bool, i64)>,
}
