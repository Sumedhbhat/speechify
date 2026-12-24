use speechify_core::recording::{self, EXTENSION};
use speechify_core::Result;
use std::path::{Path, PathBuf};

pub struct Recordings {
    dir: PathBuf,
}

pub(super) fn file(dir: &Path, name: &str) -> Result<PathBuf> {
    match Path::new(name).file_name() {
        Some(plain) if plain == name => Ok(dir.join(name)),
        _ => Err(format!("\"{name}\" is not a recording in {}", dir.display())),
    }
}

impl Recordings {
    pub fn new(dir: PathBuf) -> Recordings {
        Recordings { dir }
    }

    pub fn name(stem: &str) -> String {
        format!("{stem}.{EXTENSION}")
    }

    pub fn save(&self, name: &str, samples: &[f32]) -> Result<()> {
        let path = file(&self.dir, name)?;
        let unsaved = |e: std::io::Error| format!("Could not save the recording: {e}");
        std::fs::create_dir_all(&self.dir).map_err(unsaved)?;
        std::fs::write(path, recording::encode(samples)?).map_err(unsaved)
    }

    pub fn load(&self, name: &str) -> Result<Vec<f32>> {
        recording::decode(&self.read(name)?)
    }

    pub fn playable(&self, name: &str) -> Result<Vec<u8>> {
        recording::playable(self.read(name)?)
    }

    pub fn delete(&self, name: &str) {
        if let Ok(path) = file(&self.dir, name) {
            let _ = std::fs::remove_file(path);
        }
    }

    fn read(&self, name: &str) -> Result<Vec<u8>> {
        let path = file(&self.dir, name)?;
        std::fs::read(&path)
            .or_else(|missing| std::fs::read(path.with_extension(EXTENSION)).map_err(|_| missing))
            .map_err(|e| format!("Could not read the recording: {e}"))
    }
}
