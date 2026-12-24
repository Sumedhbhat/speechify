use crate::audio;
use crate::{err, Result};

pub const EXTENSION: &str = "flac";
const FLAC: &[u8] = b"fLaC";
const BITS: u32 = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pcm {
    pub samples: Vec<i16>,
    pub channels: u16,
    pub rate: u32,
}

pub fn encode(samples: &[f32]) -> Result<Vec<u8>> {
    Pcm::from_samples(samples).flac()
}

pub fn decode(bytes: &[u8]) -> Result<Vec<f32>> {
    Ok(Pcm::read(bytes)?.to_mono_16k())
}

pub fn playable(bytes: Vec<u8>) -> Result<Vec<u8>> {
    if is_flac(&bytes) {
        Ok(Pcm::from_flac(&bytes)?.wav())
    } else {
        Ok(bytes)
    }
}

pub fn is_flac(bytes: &[u8]) -> bool {
    bytes.starts_with(FLAC)
}

impl Pcm {
    pub fn from_samples(samples: &[f32]) -> Pcm {
        Pcm {
            samples: samples
                .iter()
                .map(|sample| (sample.clamp(-1.0, 1.0) * 32767.0) as i16)
                .collect(),
            channels: 1,
            rate: audio::RATE,
        }
    }

    pub fn read(bytes: &[u8]) -> Result<Pcm> {
        if is_flac(bytes) {
            Pcm::from_flac(bytes)
        } else {
            Pcm::from_wav(bytes)
        }
    }

    pub fn to_mono_16k(&self) -> Vec<f32> {
        let samples: Vec<f32> = self.samples.iter().map(|sample| *sample as f32 / 32768.0).collect();
        audio::to_mono_16k(&samples, self.channels, self.rate)
    }

    pub fn flac(&self) -> Result<Vec<u8>> {
        use flacenc::component::BitRepr;
        use flacenc::error::Verify;
        let config = flacenc::config::Encoder::default()
            .into_verified()
            .map_err(|(_, error)| err(error))?;
        let wide: Vec<i32> = self.samples.iter().map(|sample| i32::from(*sample)).collect();
        let source =
            flacenc::source::MemSource::from_samples(&wide, self.channels.into(), BITS as usize, self.rate as usize);
        let mut stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size).map_err(err)?;
        stream
            .stream_info_mut()
            .set_block_sizes(config.block_size, config.block_size)
            .map_err(err)?;
        let mut sink = flacenc::bitsink::ByteSink::new();
        stream.write(&mut sink).map_err(err)?;
        Ok(sink.into_inner())
    }

    pub fn from_flac(bytes: &[u8]) -> Result<Pcm> {
        let unreadable = |error: claxon::Error| format!("Could not read the recording: {error}");
        let mut reader = claxon::FlacReader::new(bytes).map_err(unreadable)?;
        let info = reader.streaminfo();
        if info.bits_per_sample != BITS {
            return Err("Only 16-bit FLAC recordings are supported".into());
        }
        let samples = reader
            .samples()
            .map(|sample| sample.map(|value| value as i16))
            .collect::<std::result::Result<Vec<i16>, _>>()
            .map_err(unreadable)?;
        if info
            .samples
            .is_some_and(|frames| frames * u64::from(info.channels) != samples.len() as u64)
        {
            return Err("The recording is cut short".into());
        }
        Ok(Pcm {
            samples,
            channels: info.channels as u16,
            rate: info.sample_rate,
        })
    }

    pub fn wav(&self) -> Vec<u8> {
        let pcm_byte_count = self.samples.len() as u32 * 2;
        let block = self.channels.max(1) * 2;
        let mut wav = Vec::with_capacity(44 + pcm_byte_count as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + pcm_byte_count).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&self.channels.max(1).to_le_bytes());
        wav.extend_from_slice(&self.rate.to_le_bytes());
        wav.extend_from_slice(&(self.rate * u32::from(block)).to_le_bytes());
        wav.extend_from_slice(&block.to_le_bytes());
        wav.extend_from_slice(&(BITS as u16).to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&pcm_byte_count.to_le_bytes());
        for sample in &self.samples {
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        wav
    }

    pub fn from_wav(bytes: &[u8]) -> Result<Pcm> {
        if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err("Not a WAV file".into());
        }
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        let (mut at, mut format) = (12, None);
        while at + 8 <= bytes.len() {
            let size = u32_at(at + 4) as usize;
            let body = at + 8;
            let end = body.saturating_add(size).min(bytes.len());
            match &bytes[at..at + 4] {
                b"fmt " if size >= 16 && end - body >= 16 => {
                    format = Some((u16_at(body), u16_at(body + 2), u32_at(body + 4), u16_at(body + 14)));
                }
                b"data" => {
                    let Some((1, channels, rate, 16)) = format else {
                        return Err("Only 16-bit PCM WAV files are supported".into());
                    };
                    let samples = bytes[body..end]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| i16::from_le_bytes(*pair))
                        .collect();
                    return Ok(Pcm {
                        samples,
                        channels,
                        rate,
                    });
                }
                _ => {}
            }
            at = body.saturating_add(size).saturating_add(size & 1);
        }
        Err("The WAV file has no audio".into())
    }
}
