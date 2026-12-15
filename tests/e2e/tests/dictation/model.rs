use speechify_core::ModelFile;
use std::path::PathBuf;

pub fn path() -> PathBuf {
    if let Some(path) = std::env::var_os("SPEECHIFY_TEST_MODEL") {
        return path.into();
    }
    let cache = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.build/models");
    ModelFile::reference().ensure(&cache, |_, _| {}).unwrap()
}
