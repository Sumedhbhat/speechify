use crate::{Result, SAMPLE_RATE};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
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

pub struct Recording {
    path: PathBuf,
    writer: Option<WavWriter<BufWriter<File>>>,
}

impl Recording {
    pub fn start(dir: &Path) -> Result<Recording> {
        fs::create_dir_all(dir)?;
        let path = (0..)
            .map(|attempt| dir.join(format!("{}-{attempt}.wav", now_millis())))
            .find(|path| !path.exists())
            .ok_or("no free name for the recording")?;
        let writer = WavWriter::create(&path, SPEC)?;
        Ok(Recording {
            path,
            writer: Some(writer),
        })
    }

    pub fn append(&mut self, samples: &[f32]) -> Result<()> {
        let Some(writer) = self.writer.as_mut() else { return Ok(()) };
        for sample in samples {
            writer.write_sample((sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16)?;
        }
        writer.flush()?;
        Ok(())
    }

    pub fn discard(mut self) {
        drop(self.writer.take());
        let _ = fs::remove_file(&self.path);
    }
}

pub fn left_over(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "wav"))
        .collect();
    paths.sort();
    paths
}

pub fn read(path: &Path) -> Result<Vec<f32>> {
    let mut reader = WavReader::open(path)?;
    let samples = reader
        .samples::<i16>()
        .map_while(std::result::Result::ok)
        .map(|sample| f32::from(sample) / 32_768.0)
        .collect();
    Ok(samples)
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis())
}
