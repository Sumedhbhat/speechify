use crate::Result;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const BUFFER: usize = 1 << 20;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TIMEOUT: Duration = Duration::from_secs(60);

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
        if target.exists() && digest_of(&target)? == self.sha256 {
            return Ok(target);
        }
        fs::create_dir_all(dir)?;
        let partial = dir.join(format!("{}.{}.partial", self.file, std::process::id()));
        let digest = self.download(&partial, &mut progress)?;
        if digest != self.sha256 {
            fs::remove_file(&partial)?;
            return Err(format!("{} has sha256 {digest}, expected {}", self.file, self.sha256).into());
        }
        fs::rename(&partial, &target)?;
        Ok(target)
    }

    fn download(&self, path: &Path, progress: &mut impl FnMut(u64, u64)) -> Result<String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .build()
            .into();
        let mut response = agent.get(&self.url).call()?;
        let total = response.body().content_length().unwrap_or(0);
        let mut file = BufWriter::new(File::create(path)?);
        let digest = copy_hashing(&mut response.body_mut().as_reader(), &mut file, |received| {
            progress(received, total);
        })?;
        file.flush()?;
        Ok(digest)
    }
}

fn digest_of(path: &Path) -> Result<String> {
    copy_hashing(&mut File::open(path)?, &mut std::io::sink(), |_| {})
}

fn copy_hashing(from: &mut impl Read, to: &mut impl Write, mut progress: impl FnMut(u64)) -> Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; BUFFER];
    let mut copied = 0;
    loop {
        let read = from.read(&mut buffer)?;
        if read == 0 {
            return Ok(hex::encode(hasher.finalize()));
        }
        to.write_all(&buffer[..read])?;
        hasher.update(&buffer[..read]);
        copied += read as u64;
        progress(copied);
    }
}
