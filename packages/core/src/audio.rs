use crate::Result;

pub const RATE: u32 = 16_000;
#[cfg_attr(feature = "fakes", visibility::make(pub))]
const FRAME: usize = 320;
pub const MIN_SPEECH_MS: u64 = 160;

pub fn to_mono_16k(samples: &[f32], channels: u16, rate: u32) -> Vec<f32> {
    let channels = channels.max(1) as usize;
    let mono: Vec<f32> = samples
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect();
    let mut resampler = Resampler::new(rate);
    let mut out = resampler.push(&mono);
    out.extend(resampler.finish());
    out
}

#[derive(Debug, Clone)]
pub struct Resampler {
    step: f64,
    held: Vec<f32>,
    offset: usize,
    received: usize,
    produced: usize,
}

impl Resampler {
    pub fn new(rate: u32) -> Resampler {
        Resampler {
            step: if rate == 0 { 1.0 } else { rate as f64 / RATE as f64 },
            held: Vec::new(),
            offset: 0,
            received: 0,
            produced: 0,
        }
    }

    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        self.held.extend_from_slice(input);
        self.received += input.len();
        self.emit(|index, received| index + 1 < received)
    }

    pub fn finish(&mut self) -> Vec<f32> {
        self.emit(|_, _| true)
    }

    fn emit(&mut self, ready: impl Fn(usize, usize) -> bool) -> Vec<f32> {
        let mut out = Vec::new();
        let total = (self.received as f64 / self.step) as usize;
        while self.produced < total {
            let position = self.produced as f64 * self.step;
            let index = position as usize;
            if !ready(index, self.received) {
                break;
            }
            let here = self.held[index - self.offset];
            let next = self.held[(index + 1).min(self.received - 1) - self.offset];
            out.push(here + (next - here) * (position - index as f64) as f32);
            self.produced += 1;
        }
        let needed = ((self.produced as f64 * self.step) as usize).min(self.received);
        self.held.drain(..needed - self.offset);
        self.offset = needed;
        out
    }
}

#[cfg_attr(feature = "fakes", visibility::make(pub))]
fn rms(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return 0.0;
    }
    (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt()
}

pub fn level(samples: &[f32]) -> f32 {
    let db = 20.0 * rms(samples).max(1e-6).log10();
    ((db + 50.0) / 40.0).clamp(0.0, 1.0)
}

// Tuned for quiet speech: deliberately below Silero's 0.5 default so soft and whispered speech is kept.
pub const DETECTION: crate::native::Detection = crate::native::Detection {
    threshold: 0.35,
    min_speech_ms: 200,
    min_silence_ms: 300,
};

// Tuned for very soft whispers the detector rejects, again well below Silero's 0.5 default.
pub const FALLBACK_THRESHOLD: f64 = 0.15;

const NO_SIGNAL: f32 = 1e-4;
const TARGET_PEAK: f32 = 0.25;
const MAX_GAIN: f32 = 316.0;
const LEAD_SAMPLES: usize = 3200;
const TAIL_SAMPLES: usize = 4800;

pub fn normalize(samples: &[f32]) -> Option<Vec<f32>> {
    let mut magnitudes: Vec<f32> = samples.iter().map(|sample| sample.abs()).collect();
    let rank = magnitudes.len().checked_sub(1)? * 995 / 1000;
    let (_, peak, _) = magnitudes.select_nth_unstable_by(rank, |a, b| a.total_cmp(b));
    if *peak < NO_SIGNAL {
        return None;
    }
    let gain = (TARGET_PEAK / *peak).clamp(1.0, MAX_GAIN);
    Some(samples.iter().map(|sample| (sample * gain).clamp(-1.0, 1.0)).collect())
}

pub fn trim_to(samples: &[f32], regions: &[std::ops::Range<usize>], also: Option<std::ops::Range<usize>>) -> Trimmed {
    let (Some(first), Some(last)) = (regions.first(), regions.last()) else { return Trimmed::default() };
    let (lead, tail) = also.map_or((usize::MAX, 0), |span| (span.start, span.end));
    let start = first.start.saturating_sub(LEAD_SAMPLES).min(lead).min(samples.len());
    let end = (last.end + TAIL_SAMPLES).max(tail).clamp(start, samples.len());
    let spoken: usize = regions.iter().map(|region| region.len()).sum();
    Trimmed {
        samples: samples[start..end].to_vec(),
        speech_ms: spoken as u64 * 1000 / RATE as u64,
        span: start..end,
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Trimmed {
    pub samples: Vec<f32>,
    pub speech_ms: u64,
    pub span: std::ops::Range<usize>,
}

pub fn trim(samples: &[f32]) -> Trimmed {
    let Some((span, speech_ms, peak)) = loudness(samples) else { return Trimmed::default() };
    let (start, end) = (span.start, span.end);
    Trimmed {
        samples: {
            let amplitude = samples[start..end].iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
            let gain = (0.02 / peak).min(16.0).min(0.9 / amplitude).max(1.0);
            samples[start..end].iter().map(|s| s * gain).collect()
        },
        speech_ms,
        span: start..end,
    }
}

pub fn loudness_span(samples: &[f32]) -> Option<std::ops::Range<usize>> {
    loudness(samples).map(|(span, _, _)| span)
}

fn loudness(samples: &[f32]) -> Option<(std::ops::Range<usize>, u64, f32)> {
    let energies: Vec<f32> = samples.chunks(FRAME).map(rms).collect();
    let mut sorted = energies.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let noise = sorted.get(sorted.len() / 10).copied().unwrap_or(0.0);
    let peak = sorted.last().copied().unwrap_or(0.0);
    let threshold = (noise * 3.0).min(0.03).max(peak * 0.12).max(1e-6);
    let speech: Vec<usize> = (0..energies.len()).filter(|i| energies[*i] > threshold).collect();
    let speech_ms = speech.len() as u64 * 20;
    let (first, last) = (speech.first()?, speech.last()?);
    let sustained = energies
        .windows(4)
        .any(|run| run.iter().all(|energy| *energy > threshold));
    if speech_ms < MIN_SPEECH_MS || !sustained {
        return None;
    }
    let start = first.saturating_sub(10) * FRAME;
    let end = ((last + 15) * FRAME).min(samples.len());
    Some((start..end, speech_ms, peak))
}

pub fn encode_wav(samples: &[f32]) -> Vec<u8> {
    let pcm_byte_count = samples.len() as u32 * 2;
    let mut wav = Vec::with_capacity(44 + pcm_byte_count as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + pcm_byte_count).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&pcm_byte_count.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&((sample.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    wav
}

pub fn decode_wav(bytes: &[u8]) -> Result<Vec<f32>> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Not a WAV file".into());
    }
    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let (mut at, mut format) = (12, None);
    while at + 8 <= bytes.len() {
        let size = u32_at(at + 4) as usize;
        let body = at + 8;
        let end = (body + size).min(bytes.len());
        match &bytes[at..at + 4] {
            b"fmt " if size >= 16 && end - body >= 16 => {
                format = Some((u16_at(body), u16_at(body + 2), u32_at(body + 4), u16_at(body + 14)));
            }
            b"data" => {
                let Some((1, channels, rate, 16)) = format else {
                    return Err("Only 16-bit PCM WAV files are supported".into());
                };
                let samples: Vec<f32> = bytes[body..end]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0)
                    .collect();
                return Ok(to_mono_16k(&samples, channels, rate));
            }
            _ => {}
        }
        at = body + size + (size & 1);
    }
    Err("The WAV file has no audio".into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chime {
    Start,
    Stop,
    Error,
}

pub fn chime(kind: Chime, rate: u32) -> Vec<f32> {
    let notes: [f32; 2] = match kind {
        Chime::Start => [587.33, 880.0],
        Chime::Stop => [880.0, 587.33],
        Chime::Error => [311.13, 233.08],
    };
    let per_note = (rate as f32 * 0.07) as usize;
    let mut samples = Vec::with_capacity(per_note * 2);
    for frequency in notes {
        for i in 0..per_note {
            let elapsed_seconds = i as f32 / rate as f32;
            let envelope = (i as f32 / 60.0).min(1.0) * (1.0 - i as f32 / per_note as f32).powi(2);
            samples.push((elapsed_seconds * frequency * std::f32::consts::TAU).sin() * envelope * 0.25);
        }
    }
    samples
}

#[cfg(any(test, feature = "fakes"))]
pub fn tone(ms: usize, amplitude: f32) -> Vec<f32> {
    (0..ms * 16).map(|i| (i as f32 * 0.05).sin() * amplitude).collect()
}
