use crate::Result;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const BUFFER: usize = 1 << 20;

#[derive(Clone, Debug, Deserialize)]
pub struct ModelFile {
    pub file: String,
    pub url: String,
    pub sha256: String,
}

impl ModelFile {
    pub fn reference() -> ModelFile {
        serde_json::from_str(include_str!("../model.json")).expect("model.json is valid")
    }

    pub fn ensure(&self, dir: &Path, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf> {
        let target = dir.join(&self.file);
        if target.exists() {
            return Ok(target);
        }
        fs::create_dir_all(dir)?;
        let partial = dir.join(format!("{}.partial", self.file));
        let digest = self.download(&partial, &mut progress)?;
        if digest != self.sha256 {
            fs::remove_file(&partial)?;
            return Err(format!("{} has sha256 {digest}, expected {}", self.file, self.sha256).into());
        }
        fs::rename(&partial, &target)?;
        Ok(target)
    }

    fn download(&self, path: &Path, progress: &mut impl FnMut(u64, u64)) -> Result<String> {
        let mut response = ureq::get(&self.url).call()?;
        let total = response.body().content_length().unwrap_or(0);
        let mut body = response.body_mut().as_reader();
        let mut file = BufWriter::new(File::create(path)?);
        let mut hasher = Sha256::new();
        let mut buffer = vec![0; BUFFER];
        let mut received = 0;
        loop {
            let read = body.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])?;
            hasher.update(&buffer[..read]);
            received += read as u64;
            progress(received, total);
        }
        file.flush()?;
        Ok(hex::encode(hasher.finalize()))
    }
}
