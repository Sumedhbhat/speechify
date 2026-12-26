#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Transcript {
    pub committed: String,
    pub tentative: String,
}
