use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Day {
    /// YYYY-MM-DD in the user's time zone.
    pub date: String,
    pub words: u32,
    /// 0 none, then 1-249, 250-499, 500-749 and 750 or more.
    pub band: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Share {
    pub name: String,
    pub words: u32,
    pub dictations: u32,
    pub share: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct Insights {
    pub words: u32,
    pub dictations: u32,
    pub minutes_spoken: f64,
    pub wpm: u32,
    pub minutes_saved: u32,
    pub fixes: u32,
    pub today_words: u32,
    pub week_words: u32,
    pub streak: u32,
    pub longest_streak: u32,
    pub active_days: u32,
    pub days: Vec<Day>,
    pub apps: Vec<Share>,
    pub categories: Vec<Share>,
    pub hours: Vec<u32>,
    /// Words by weekday, Monday first.
    pub weekdays: Vec<u32>,
    /// Time from releasing the key to the text appearing.
    pub median_ms: u32,
    pub p95_ms: u32,
    pub rewritten_share: f64,
    /// Reserved for validated accuracy. Teacher agreement is not accuracy;
    /// keep this null for clients that still label it that way.
    pub accuracy: Option<f64>,
    /// 1 minus mean teacher disagreement, not ground-truth accuracy.
    pub teacher_agreement: Option<f64>,
    pub reviewed: u32,
}
