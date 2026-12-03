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
    let float = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x03\0\x01\0\x80\x3e\0\0\0\x7d\0\0\x04\0\x20\0data\x04\0\0\0\0\0\0\0";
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
