use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Day {
    pub date: String,
    pub words: u32,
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
    pub weekdays: Vec<u32>,
    pub median_ms: u32,
    pub p95_ms: u32,
    pub rewritten_share: f64,
    // Reserved for validated accuracy and kept null: teacher agreement is not accuracy.
    pub accuracy: Option<f64>,
    pub teacher_agreement: Option<f64>,
    pub reviewed: u32,
}
