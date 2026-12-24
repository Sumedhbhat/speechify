mod compaction;
mod recordings;

pub fn speech() -> Vec<f32> {
    let mut samples = speechify_core::audio::tone(800, 0.3);
    samples.extend(vec![0.0; 4000]);
    samples
}
