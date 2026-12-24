use speechify_core::recording::{self, EXTENSION};
use speechify_core::Result;
use std::path::PathBuf;

pub struct Recordings {
    dir: PathBuf,
}

impl Recordings {
    pub fn new(dir: PathBuf) -> Recordings {
        Recordings { dir }
    }

    pub fn name(stem: &str) -> String {
        format!("{stem}.{EXTENSION}")
    }

    pub fn save(&self, name: &str, samples: &[f32]) -> Result<()> {
        let unsaved = |e: std::io::Error| format!("Could not save the recording: {e}");
        std::fs::create_dir_all(&self.dir).map_err(unsaved)?;
        std::fs::write(self.dir.join(name), recording::encode(samples)?).map_err(unsaved)
    }

    pub fn load(&self, name: &str) -> Result<Vec<f32>> {
        recording::decode(&self.read(name)?)
    }

    pub fn playable(&self, name: &str) -> Result<Vec<u8>> {
        recording::playable(self.read(name)?)
    }

    pub fn delete(&self, name: &str) {
        let path = self.dir.join(name);
        for extension in [EXTENSION, "wav", "part"] {
            let _ = std::fs::remove_file(path.with_extension(extension));
        }
        let _ = std::fs::remove_file(path);
    }

    fn read(&self, name: &str) -> Result<Vec<u8>> {
        std::fs::read(self.dir.join(name))
            .or_else(|missing| std::fs::read(self.compressed(name)).map_err(|_| missing))
            .map_err(|e| format!("Could not read the recording: {e}"))
    }

    fn compressed(&self, name: &str) -> PathBuf {
        self.dir.join(name).with_extension(EXTENSION)
    }
}
