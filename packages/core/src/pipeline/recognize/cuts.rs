use crate::audio::RATE;

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(crate) const MS: usize = RATE as usize / 1000;
/// Pieces are at least this long: the recogniser does better with some context.
pub const MIN_PIECE_MS: usize = 3_000;
pub const PAUSE_MS: usize = 400;
pub const SETTLED_MS: usize = 700;
pub const LOOK_EVERY_MS: usize = 400;
/// A piece longer than this ends at its longest silence, however short.
pub const MAX_PIECE_MS: usize = 20_000;
pub const FEED_MS: usize = 480;
/// A streaming model this far behind the speaker cannot keep up (a laptop
/// CPU, say): it is given up, and the recording recognised in one go at the
/// end, rather than make the user wait for it to catch up.
pub const BEHIND_MS: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cuts {
    pub min_piece: usize,
    pub pause: usize,
    pub settled: usize,
    pub look_every: usize,
    pub max_piece: usize,
}

impl Default for Cuts {
    fn default() -> Cuts {
        Cuts {
            min_piece: MIN_PIECE_MS * MS,
            pause: PAUSE_MS * MS,
            settled: SETTLED_MS * MS,
            look_every: LOOK_EVERY_MS * MS,
            max_piece: MAX_PIECE_MS * MS,
        }
    }
}
