use speechify_core::audio::{encode_wav, tone, RATE};
use speechify_core::recording::*;

fn speech() -> Vec<f32> {
    let mut samples = tone(1500, 0.3);
    samples.extend(vec![0.0; 8000]);
    samples.extend(tone(500, 0.01));
    samples
}

#[test]
fn a_compressed_recording_keeps_every_sample_and_is_smaller() {
    let samples = speech();
    let wav = encode_wav(&samples);
    let flac = encode(&samples).unwrap();
    assert!(is_flac(&flac));
    assert!(flac.len() * 2 < wav.len(), "{} of {}", flac.len(), wav.len());
    assert_eq!(Pcm::read(&flac).unwrap(), Pcm::read(&wav).unwrap());
    assert_eq!(decode(&flac).unwrap(), decode(&wav).unwrap());
    assert_eq!(decode(&flac).unwrap().len(), samples.len());
}

#[test]
fn old_wav_recordings_are_compressed_without_changing_their_layout() {
    let stereo = Pcm {
        samples: (0..8000).map(|i| ((i % 400) * 40 - 8000) as i16).collect(),
        channels: 2,
        rate: 8000,
    };
    let flac = Pcm::read(&stereo.wav()).unwrap().flac().unwrap();
    assert_eq!(Pcm::read(&flac).unwrap(), stereo);
    assert_eq!(decode(&flac).unwrap().len(), 8000);
    assert_eq!(Pcm::from_samples(&[2.0, -2.0]).samples, vec![32767, -32767]);
    assert_eq!(Pcm::from_samples(&[]).rate, RATE);
}

#[test]
fn compressed_recordings_play_back_as_wav() {
    let samples = speech();
    let wav = encode_wav(&samples);
    assert_eq!(playable(encode(&samples).unwrap()).unwrap(), wav);
    assert_eq!(playable(wav.clone()).unwrap(), wav);
    assert_eq!(playable(b"RIFF".to_vec()).unwrap(), b"RIFF");
}

#[test]
fn damaged_or_unusual_recordings_are_refused() {
    let flac = encode(&speech()).unwrap();
    assert!(decode(&flac[..flac.len() / 2]).is_err());
    assert!(decode(b"fLaC").unwrap_err().starts_with("Could not read the recording"));
    let mut corrupted = flac.clone();
    let middle = corrupted.len() / 2;
    corrupted[middle] ^= 0xff;
    assert!(decode(&corrupted).is_err());
    let mut eight_bit = flac.clone();
    eight_bit[21] = (eight_bit[21] & 0x0f) | 0x70;
    assert_eq!(
        decode(&eight_bit).unwrap_err(),
        "Only 16-bit FLAC recordings are supported"
    );
    assert_eq!(decode(b"nope").unwrap_err(), "Not a WAV file");
    assert!(Pcm {
        samples: vec![0; 10],
        channels: 0,
        rate: RATE
    }
    .flac()
    .is_err());
}

#[test]
fn recordings_of_any_length_decode_after_they_are_compressed() {
    for length in [5, 4096, 16_385, 16_400, 20_479] {
        let samples = Pcm::from_samples(&tone(2000, 0.3)[..length]);
        let flac = samples.flac().unwrap();
        assert_eq!(Pcm::read(&flac).unwrap(), samples, "{length} samples");
    }
}
