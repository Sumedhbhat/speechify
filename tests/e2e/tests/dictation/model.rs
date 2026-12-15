use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
struct Model {
    file: String,
}

pub fn path() -> PathBuf {
    if let Some(path) = std::env::var_os("SPEECHIFY_TEST_MODEL") {
        return path.into();
    }
    let model: Model = serde_json::from_str(include_str!("../../model.json")).unwrap();
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../.build/models")
        .join(model.file)
}
