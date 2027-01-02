use crate::{Result, SAMPLE_RATE};
use flacenc::component::BitRepr;
use flacenc::error::Verify;
use std::path::Path;

const BITS: usize = 16;

pub fn file_name(at: u64) -> String {
    format!("{at}.flac")
}

pub fn save(folder: &Path, at: u64, audio: &[f32]) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let file = file_name(at);
    let partial = folder.join(format!("{file}.partial"));
    std::fs::write(&partial, flac(audio)?)?;
    std::fs::rename(partial, folder.join(file))?;
    Ok(())
}

fn flac(audio: &[f32]) -> Result<Vec<u8>> {
    let samples: Vec<i32> = audio
        .iter()
        .map(|sample| (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i32)
        .collect();
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|(_, error)| format!("FLAC settings: {error:?}"))?;
    let source = flacenc::source::MemSource::from_samples(&samples, 1, BITS, SAMPLE_RATE as usize);
    let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size)
        .map_err(|error| format!("FLAC encoding: {error:?}"))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream
        .write(&mut sink)
        .map_err(|error| format!("FLAC writing: {error:?}"))?;
    Ok(sink.as_slice().to_vec())
}
