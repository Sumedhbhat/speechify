use crate::{Result, SAMPLE_RATE};
use hound::{SampleFormat, WavSpec, WavWriter};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SPEC: WavSpec = WavSpec {
    channels: 1,
    sample_rate: SAMPLE_RATE,
    bits_per_sample: 16,
    sample_format: SampleFormat::Int,
};
const RIFF_HEADER: usize = 12;
const CHUNK_HEADER: usize = 8;

#[derive(Clone, Debug)]
pub struct Take {
    pub id: String,
    pub path: PathBuf,
}

impl Take {
    fn at(path: PathBuf) -> Option<Take> {
        let id = path.file_stem()?.to_str()?.to_string();
        Some(Take { id, path })
    }

    pub fn read(&self) -> Result<Vec<f32>> {
        let bytes = fs::read(&self.path)?;
        let mut at = RIFF_HEADER;
        while at + CHUNK_HEADER <= bytes.len() {
            let size = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]) as usize;
            if &bytes[at..at + 4] == b"data" {
                let samples = bytes[at + CHUNK_HEADER..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32_768.0)
                    .collect();
                return Ok(samples);
            }
            at += CHUNK_HEADER + size + (size & 1);
        }
        Ok(Vec::new())
    }

    pub fn forget(&self) {
        if let Err(error) = fs::remove_file(&self.path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, path = %self.path.display(), "could not delete a written-down recording");
        }
    }
}

pub struct Recording {
    pub take: Take,
    writer: WavWriter<BufWriter<File>>,
}

impl Recording {
    pub fn start(dir: &Path) -> Result<Recording> {
        fs::create_dir_all(dir)?;
        let path = (0..)
            .map(|attempt| dir.join(format!("{}-{attempt}.wav", now_millis())))
            .find(|path| !path.exists())
            .ok_or("no free name for the recording")?;
        let writer = WavWriter::create(&path, SPEC)?;
        let take = Take::at(path).ok_or("the recording has no usable name")?;
        Ok(Recording { take, writer })
    }

    pub fn append(&mut self, samples: &[f32]) -> Result<()> {
        for sample in samples {
            self.writer
                .write_sample((sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16)?;
        }
        self.writer.flush()?;
        Ok(())
    }
}

pub fn left_over(dir: &Path) -> Vec<Take> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "wav"))
        .collect();
    paths.sort();
    paths.into_iter().filter_map(Take::at).collect()
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis())
}
