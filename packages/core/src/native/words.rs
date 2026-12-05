/// Joins tokens into words with the recogniser's confidence in each: the
/// lowest probability among a word's tokens. A token starting with a space
/// begins a new word; control tokens such as `<|en|>` are skipped. Models that
/// report no probabilities (NaN) give no words at all.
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
