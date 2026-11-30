//! Sample conversion, silence trimming, WAV files and the bar's level meter.

use crate::Result;

/// Everything downstream works on 16 kHz mono.
pub const RATE: u32 = 16_000;
const FRAME: usize = 320; // 20 ms
/// Speech shorter than this is a cough or a key click.
pub const MIN_SPEECH_MS: u64 = 160;

/// Mixes to mono and resamples to 16 kHz by linear interpolation, which
/// is plenty for speech recognition and costs almost nothing.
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

/// Converts mono audio to 16 kHz as it arrives, so a recording can be
/// recognised while it is still going. Feeding a recording in any number of
/// parts gives exactly the samples `to_mono_16k` gives for the whole of it.
#[derive(Debug, Clone)]
pub struct Resampler {
    step: f64,
    /// Input not yet fully used; `held[0]` is input sample number `offset`.
    held: Vec<f32>,
    offset: usize,
    /// Input samples received and output samples produced so far.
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

    /// The 16 kHz samples that `input` completes.
    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        self.held.extend_from_slice(input);
        self.received += input.len();
        // An output sample needs the input sample after it, unless it is the last.
        self.emit(|index, received| index + 1 < received)
    }

    /// The last samples, once the recording has ended.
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
        // Keep only the input the next output sample still needs.
        let needed = ((self.produced as f64 * self.step) as usize).min(self.received);
        self.held.drain(..needed - self.offset);
        self.offset = needed;
        out
    }
}

fn rms(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return 0.0;
    }
    (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt()
}

/// Loudness from 0 to 1 for the bar's animation: -50 dB and below is 0.
pub fn level(samples: &[f32]) -> f32 {
    let db = 20.0 * rms(samples).max(1e-6).log10();
    ((db + 50.0) / 40.0).clamp(0.0, 1.0)
}

/// The voice detector's settings. A lower threshold than Silero's default
/// (0.5) keeps soft and whispered speech; the minimum length still rejects
/// taps and clicks. Chosen on the development half of the test set in
/// docs/evaluation.md, not on the half it is reported on.
pub const DETECTION: crate::native::Detection = crate::native::Detection {
    threshold: 0.35,
    min_speech_ms: 200,
    min_silence_ms: 300,
};

/// The second, lower threshold for recordings the detector rejects but that
/// have sustained sound above their background: very soft whispers. Chosen
/// on the development half: it kept every whispered clip there, and let
/// through a third of non-speech sounds, half as many as loudness alone.
pub const FALLBACK_THRESHOLD: f64 = 0.15;

/// Below this the microphone delivered no usable signal (about -80 dBFS):
/// it is muted, unplugged or switched off.
const NO_SIGNAL: f32 = 1e-4;
/// Quiet recordings are raised until their loud moments reach this level.
const TARGET_PEAK: f32 = 0.25;
/// At most 50 dB of gain, so a near-silent microphone is not turned into hiss.
const MAX_GAIN: f32 = 316.0;
/// Room kept before and after detected speech so word edges are not cut.
const LEAD_SAMPLES: usize = 3200; // 200 ms
const TAIL_SAMPLES: usize = 4800; // 300 ms

/// Raises a quiet recording to a normal level. The gain comes from the
/// 99.5th-percentile sample, so a single loud click does not stop a soft
/// voice from being raised. Loud recordings are left as they are. Returns
/// `None` when there is no signal at all.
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

/// Cuts a recording down to the detected speech, with a little room around
/// it. No regions means no speech. `also` widens the cut: the voice detector
/// is least sure at the soft start and end of whispered speech, and cutting
/// there loses words, so the loudness span is kept as well.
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
    /// Time spent speaking, used for words-per-minute.
    pub speech_ms: u64,
    /// Where the kept samples sit in the original recording.
    pub span: std::ops::Range<usize>,
}

/// Cuts leading and trailing silence. Returns no samples when nobody spoke,
/// which also keeps the recogniser from inventing words out of noise.
pub fn trim(samples: &[f32]) -> Trimmed {
    let Some((span, speech_ms, peak)) = loudness(samples) else { return Trimmed::default() };
    let (start, end) = (span.start, span.end);
    Trimmed {
        // Raise only quiet, already-detected speech. Bound both amplification
        // and sample peaks; silence/noise is never amplified into speech.
        samples: {
            let amplitude = samples[start..end].iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
            let gain = (0.02 / peak).min(16.0).min(0.9 / amplitude).max(1.0);
            samples[start..end].iter().map(|s| s * gain).collect()
        },
        speech_ms,
        span: start..end,
    }
}

/// Where a recording is louder than its own background, with room around
/// it: (sample span, sound time, loudest frame). `None` for no sustained sound.
/// Being relative to the room, it follows soft whispered syllables that a
/// voice detector is less sure of.
pub fn loudness_span(samples: &[f32]) -> Option<std::ops::Range<usize>> {
    loudness(samples).map(|(span, _, _)| span)
}

pub fn loud_stretches(samples: &[f32]) -> Vec<std::ops::Range<usize>> {
    if loudness(samples).is_none() {
        return Vec::new();
    }
    let (energies, threshold, _) = frames(samples);
    let mut stretches: Vec<std::ops::Range<usize>> = Vec::new();
    for (index, _) in energies.iter().enumerate().filter(|(_, energy)| **energy > threshold) {
        let start = index.saturating_sub(10) * FRAME;
        let end = ((index + 15) * FRAME).min(samples.len());
        match stretches.last_mut() {
            Some(last) if last.end >= start => last.end = end,
            _ => stretches.push(start..end),
        }
    }
    stretches
}

fn frames(samples: &[f32]) -> (Vec<f32>, f32, f32) {
    let energies: Vec<f32> = samples.chunks(FRAME).map(rms).collect();
    let mut sorted = energies.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let noise = sorted.get(sorted.len() / 10).copied().unwrap_or(0.0);
    let peak = sorted.last().copied().unwrap_or(0.0);
    // Quiet speech needs contrast with the room, not a fixed microphone gain.
    // Retain the ceiling for recordings spoken throughout at normal volume.
    let threshold = (noise * 3.0).min(0.03).max(peak * 0.12).max(1e-6);
    (energies, threshold, peak)
}

fn loudness(samples: &[f32]) -> Option<(std::ops::Range<usize>, u64, f32)> {
    let (energies, threshold, peak) = frames(samples);
    let speech: Vec<usize> = (0..energies.len()).filter(|i| energies[*i] > threshold).collect();
    let speech_ms = speech.len() as u64 * 20;
    let (first, last) = (speech.first()?, speech.last()?);
    // Isolated clicks can accumulate 160 ms over a long recording. Require
    // at least one sustained 80 ms sound as well as enough total speech.
    let sustained = energies
        .windows(4)
        .any(|run| run.iter().all(|energy| *energy > threshold));
    if speech_ms < MIN_SPEECH_MS || !sustained {
        return None;
    }
    // Keep a little room so word edges are not clipped.
    let start = first.saturating_sub(10) * FRAME;
    let end = ((last + 15) * FRAME).min(samples.len());
    Some((start..end, speech_ms, peak))
}

/// 16-bit mono WAV at 16 kHz.
pub fn encode_wav(samples: &[f32]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&((sample.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Reads 16-bit PCM WAV of any rate and channel count into 16 kHz mono.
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

/// A short two-note cue, synthesised so the app ships no sound files.
pub fn chime(kind: Chime, rate: u32) -> Vec<f32> {
    let notes: [f32; 2] = match kind {
        Chime::Start => [587.33, 880.0],
        Chime::Stop => [880.0, 587.33],
        Chime::Error => [311.13, 233.08],
    };
    let per_note = (rate as f32 * 0.07) as usize;
    let mut out = Vec::with_capacity(per_note * 2);
    for frequency in notes {
        for i in 0..per_note {
            let t = i as f32 / rate as f32;
            // Fast attack, smooth decay: a soft "tick" rather than a beep.
            let envelope = (i as f32 / 60.0).min(1.0) * (1.0 - i as f32 / per_note as f32).powi(2);
            out.push((t * frequency * std::f32::consts::TAU).sin() * envelope * 0.25);
        }
    }
    out
}

#[cfg(any(test, feature = "fakes"))]
pub fn tone(ms: usize, amplitude: f32) -> Vec<f32> {
    (0..ms * 16).map(|i| (i as f32 * 0.05).sin() * amplitude).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_recordings_are_raised_and_silence_is_refused() {
        assert_eq!(normalize(&[]), None);
        assert_eq!(normalize(&[0.0; 1000]), None);
        assert_eq!(normalize(&[0.00005; 1000]), None);
        let raised = normalize(&tone(500, 0.01)).unwrap();
        let peak = raised.iter().fold(0f32, |peak, s| peak.max(s.abs()));
        assert!((0.24..=0.26).contains(&peak), "{peak}");
        let loud = tone(500, 0.6);
        assert_eq!(normalize(&loud).unwrap(), loud);
        // At most 50 dB of gain.
        assert!((normalize(&[0.0002; 1000]).unwrap()[0] - 0.0632).abs() < 1e-3);
        // One loud click neither stops a soft voice being raised nor overflows.
        let mut clicked = tone(1000, 0.01);
        clicked[100] = 0.9;
        let raised = normalize(&clicked).unwrap();
        assert_eq!(raised[100], 1.0);
        assert!(raised.iter().filter(|s| s.abs() > 0.2).count() > 100);
    }

    #[test]
    fn trims_to_detected_speech_with_room_around_it() {
        let samples: Vec<f32> = (0..32_000).map(|i| i as f32).collect();
        assert_eq!(trim_to(&samples, &[], None), Trimmed::default());
        let both = trim_to(&samples, &[8000..12_000, 16_000..20_000], None);
        assert_eq!(
            (both.samples[0], both.samples.len(), both.speech_ms),
            (4800.0, 20_000, 500)
        );
        assert_eq!(both.span, 4800..24_800);
        let edges = trim_to(&samples, std::slice::from_ref(&(1000..31_000)), None);
        assert_eq!(
            (edges.samples[0], edges.samples.len(), edges.speech_ms),
            (0.0, 32_000, 1875)
        );
        let past = trim_to(&samples, std::slice::from_ref(&(40_000..41_000)), None);
        assert_eq!((past.samples.len(), past.speech_ms), (0, 62));
        // The loudness span widens the cut on either side, never narrows it.
        let soft_edges = trim_to(&samples, std::slice::from_ref(&(16_000..20_000)), Some(2000..30_000));
        assert_eq!(
            (soft_edges.samples[0], soft_edges.samples.len(), soft_edges.speech_ms),
            (2000.0, 28_000, 250)
        );
        let inside = trim_to(&samples, std::slice::from_ref(&(16_000..20_000)), Some(17_000..18_000));
        assert_eq!((inside.samples[0], inside.samples.len()), (12_800.0, 12_000));
        assert_eq!(trim_to(&samples, &[], Some(0..32_000)), Trimmed::default());
        assert_eq!(loudness_span(&[0.0; 16_000]), None);
    }

    #[test]
    fn mixes_and_resamples() {
        assert_eq!(to_mono_16k(&[0.2, 0.4, -1.0, 1.0], 2, RATE), vec![0.3, 0.0]);
        let down = to_mono_16k(&vec![0.5; 48_000], 1, 48_000);
        assert_eq!(down.len(), 16_000);
        assert!(down.iter().all(|s| (*s - 0.5).abs() < 1e-6));
        let up = to_mono_16k(&[0.0, 1.0], 1, 8_000);
        assert_eq!(up, vec![0.0, 0.5, 1.0, 1.0]);
        assert!(to_mono_16k(&[], 0, 44_100).is_empty());
        assert_eq!(to_mono_16k(&[0.1], 1, 0), vec![0.1]);
    }

    #[test]
    fn resampling_in_parts_matches_resampling_the_whole() {
        // The interpolation the app has always used, written out directly.
        let whole = |mono: &[f32], rate: u32| -> Vec<f32> {
            if rate == RATE || mono.is_empty() {
                return mono.to_vec();
            }
            let step = rate as f64 / RATE as f64;
            (0..(mono.len() as f64 / step) as usize)
                .map(|i| {
                    let position = i as f64 * step;
                    let index = position as usize;
                    let next = mono[(index + 1).min(mono.len() - 1)];
                    mono[index] + (next - mono[index]) * (position - index as f64) as f32
                })
                .collect()
        };
        let signal: Vec<f32> = (0..20_011).map(|i| ((i * 7919) % 1000) as f32 / 1000.0 - 0.5).collect();
        for rate in [8_000, 16_000, 22_050, 44_100, 48_000, 96_000] {
            for part in [1, 7, 441, 480, 1024, 20_011] {
                let mut resampler = Resampler::new(rate);
                let mut out = Vec::new();
                for piece in signal.chunks(part) {
                    out.extend(resampler.push(piece));
                }
                out.extend(resampler.finish());
                assert_eq!(out, whole(&signal, rate), "{rate} Hz in parts of {part}");
            }
        }
        // Nothing in, nothing out; a second finish adds nothing.
        let mut idle = Resampler::new(48_000);
        assert!(idle.push(&[]).is_empty() && idle.finish().is_empty());
        let mut done = Resampler::new(RATE);
        done.push(&[0.5; 3000]);
        assert_eq!(done.finish().len(), 1);
        assert!(done.finish().is_empty());
    }

    #[test]
    fn level_tracks_loudness() {
        assert_eq!(level(&[]), 0.0);
        assert_eq!(level(&[0.0; 100]), 0.0);
        assert_eq!(level(&[1.0; 100]), 1.0);
        let quiet = level(&tone(50, 0.02));
        let loud = level(&tone(50, 0.3));
        assert!(0.0 < quiet && quiet < loud && loud < 1.0);
    }

    #[test]
    fn trims_to_the_spoken_part() {
        let mut clip = vec![0.0005; 16_000];
        clip.extend(tone(1000, 0.3));
        clip.extend(vec![0.0005; 16_000]);
        let trimmed = trim(&clip);
        assert_eq!(trimmed.speech_ms, 1000);
        assert_eq!(trimmed.samples.len(), 16_000 + 10 * FRAME + 14 * FRAME);
        // Speech running to the very end is not cut short.
        let abrupt = trim(&tone(400, 0.3));
        assert_eq!(abrupt.samples.len(), 6400);
        assert_eq!(abrupt.span, 0..6400);
    }

    #[test]
    fn silence_and_clicks_yield_nothing() {
        assert_eq!(trim(&[]), Trimmed::default());
        assert!(trim(&vec![0.001; 32_000]).samples.is_empty());
        let mut click = vec![0.0; 16_000];
        click.extend(tone(60, 0.5));
        click.extend(vec![0.0; 16_000]);
        assert!(trim(&click).samples.is_empty());
    }

    #[test]
    fn quiet_clear_speech_survives_independent_of_microphone_gain() {
        // The discarded evaluation recording peaked below 0.004 RMS. Model
        // its syllable envelope and a much quieter room without dataset audio.
        let mut clip = vec![0.00005; 16000];
        for amplitude in [0.001, 0.005, 0.002, 0.004] {
            clip.extend(tone(200, amplitude));
            clip.extend(vec![0.00005; 1600]);
        }
        clip.extend(vec![0.00005; 16000]);
        let quiet = trim(&clip);
        assert_eq!(quiet.speech_ms, 800);
        assert!(rms(&quiet.samples) > rms(&clip) * 3.0);
        let normal = trim(&clip.iter().map(|s| s * 100.0).collect::<Vec<_>>());
        assert_eq!(normal.speech_ms, quiet.speech_ms);
        assert_eq!(normal.samples.len(), quiet.samples.len());
    }

    #[test]
    fn room_noise_and_repeated_short_clicks_are_not_speech() {
        let room: Vec<f32> = (0..32000)
            .map(|i| ((i * 7919 % 997) as f32 / 997.0 - 0.5) * 0.006)
            .collect();
        assert!(trim(&room).samples.is_empty());
        let mut clicks = Vec::new();
        for _ in 0..12 {
            clicks.extend(tone(20, 0.1));
            clicks.extend(vec![0.0; 3200]);
        }
        assert!(trim(&clicks).samples.is_empty());
        assert!(trim(&vec![0.0; 32000]).samples.is_empty());
    }

    #[test]
    fn wav_round_trip() {
        let samples = vec![0.0, 0.5, -0.5, 1.0, -1.0];
        let decoded = decode_wav(&encode_wav(&samples)).unwrap();
        assert_eq!(decoded.len(), 5);
        assert!(decoded.iter().zip(&samples).all(|(a, b)| (a - b).abs() < 0.001));
    }

    #[test]
    fn reads_other_layouts_and_rejects_the_rest() {
        // Stereo 8 kHz with a LIST chunk of odd length before the data.
        let mut wav = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0\x01\0\x02\0\x40\x1f\0\0\0\x7d\0\0\x04\0\x10\0data\x08\0\0\0".to_vec();
        wav.extend_from_slice(&[0, 0x40, 0, 0x40, 0, 0x20, 0, 0x20]);
        assert_eq!(decode_wav(&wav).unwrap(), vec![0.5, 0.375, 0.25, 0.25]);
        assert_eq!(decode_wav(b"nope").unwrap_err(), "Not a WAV file");
        assert_eq!(
            decode_wav(b"RIFF\0\0\0\0WAVE").unwrap_err(),
            "The WAV file has no audio"
        );
        assert_eq!(
            decode_wav(b"RIFF\0\0\0\0WAVEdata\x02\0\0\0\0\0").unwrap_err(),
            "Only 16-bit PCM WAV files are supported"
        );
        let float =
            b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x03\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x04\0\x20\0data\x04\0\0\0\0\0\0\0";
        assert_eq!(
            decode_wav(float).unwrap_err(),
            "Only 16-bit PCM WAV files are supported"
        );
    }

    #[test]
    fn chimes_are_short_and_quiet() {
        for kind in [Chime::Start, Chime::Stop, Chime::Error] {
            let sound = chime(kind, 48_000);
            assert_eq!(sound.len(), 6720);
            assert!(sound.iter().all(|s| s.abs() <= 0.25));
            assert!(sound.iter().any(|s| s.abs() > 0.05));
        }
        assert_ne!(chime(Chime::Start, 48_000), chime(Chime::Stop, 48_000));
    }
}
