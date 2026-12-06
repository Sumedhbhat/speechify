/// Models that report no token probabilities give NaN.
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn group(pieces: impl Iterator<Item = (String, f32)>) -> Vec<crate::asr::Heard> {
    let mut words: Vec<crate::asr::Heard> = Vec::new();
    for (piece, p) in pieces {
        if piece.trim().is_empty() || piece.starts_with("<|") || piece.starts_with("[_") {
            continue;
        }
        let fresh = words.is_empty() || piece.starts_with([' ', '\u{2581}']);
        let bare = piece.trim_start_matches([' ', '\u{2581}']).to_string();
        match words.last_mut().filter(|_| !fresh) {
            Some(word) => {
                word.word.push_str(&bare);
                word.p = word.p.min(p);
            }
            None => words.push(crate::asr::Heard { word: bare, p }),
        }
    }
    if words.iter().all(|word| word.p.is_finite()) {
        words
    } else {
        Vec::new()
    }
}
