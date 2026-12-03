use super::to_mono;

#[test]
fn integer_pcm_is_normalized_and_channels_are_averaged() {
    let mut mono = Vec::new();
    to_mono(&[i16::MIN, 0, 0, 0], 2, &mut mono);
    assert_eq!(mono, vec![-0.5, 0.0]);
    to_mono(&[32768_u16, 32768, 0, 0], 2, &mut mono);
    assert_eq!(mono, vec![0.0, -1.0]);
    to_mono(&[0.25_f64, 0.75, -0.25, -0.75, 99.0], 2, &mut mono);
    assert_eq!(mono, vec![0.5, -0.5]);
}
