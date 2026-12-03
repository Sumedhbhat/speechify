use serde::Serialize;
use speechify_core::store::{Clock, Dictation, Outcome};
use std::collections::BTreeMap;

const TYPING_WPM: f64 = 40.0;
const WEEKS: i64 = 26;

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
    /// Fraction of all words, 0 to 1.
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
    /// Words by hour of day, 0 to 23.
    pub hours: Vec<u32>,
    /// Words by weekday, Monday first.
    pub weekdays: Vec<u32>,
    /// Time from releasing the key to the text appearing.
    pub median_ms: u32,
    pub p95_ms: u32,
    /// Fraction of dictations the language model rewrote.
    pub rewritten_share: f64,
    /// Reserved for validated accuracy. Teacher agreement is not accuracy;
    /// keep this null for clients that still label it that way.
    pub accuracy: Option<f64>,
    /// 1 minus mean teacher disagreement, not ground-truth accuracy.
    pub teacher_agreement: Option<f64>,
    pub reviewed: u32,
}

fn local_day(dictation: &Dictation) -> i64 {
    (dictation.created_at + dictation.offset_min as i64 * 60).div_euclid(86_400)
}

/// Days since the epoch to a calendar date (Howard Hinnant's algorithm).
fn date(day: i64) -> String {
    let shifted_day = day + 719_468;
    let era = shifted_day.div_euclid(146_097);
    let day_of_era = shifted_day.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_based_month = (5 * day_of_year + 2) / 153;
    let (day_of_month, month) = (
        day_of_year - (153 * march_based_month + 2) / 5 + 1,
        if march_based_month < 10 { march_based_month + 3 } else { march_based_month - 9 },
    );
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

fn band(words: u32) -> u8 {
    match words {
        0 => 0,
        1..=249 => 1,
        250..=499 => 2,
        500..=749 => 3,
        _ => 4,
    }
}

fn shares(groups: BTreeMap<String, (u32, u32)>, total: u32, limit: usize) -> Vec<Share> {
    let mut list: Vec<Share> = groups
        .into_iter()
        .map(|(name, (words, dictations))| Share {
            name,
            words,
            dictations,
            share: words as f64 / total.max(1) as f64,
        })
        .collect();
    list.sort_by(|a, b| b.words.cmp(&a.words).then(a.name.cmp(&b.name)));
    list.truncate(limit);
    list
}

fn percentile(sorted: &[u32], fraction: f64) -> u32 {
    if sorted.is_empty() {
        return 0;
    }
    sorted[((sorted.len() - 1) as f64 * fraction).round() as usize]
}

pub(crate) fn compute(dictations: &[Dictation], clock: Clock) -> Insights {
    let today = (clock.now + clock.offset_min as i64 * 60).div_euclid(86_400);
    let delivered_dictations: Vec<&Dictation> = dictations
        .iter()
        .filter(|dictation| matches!(dictation.outcome, Outcome::Pasted | Outcome::Copied) && dictation.words > 0)
        .collect();
    let mut insights = Insights {
        hours: vec![0; 24],
        weekdays: vec![0; 7],
        ..Insights::default()
    };
    let mut words_by_day: BTreeMap<i64, u32> = BTreeMap::new();
    let (mut apps, mut categories) = (BTreeMap::new(), BTreeMap::new());
    let (mut speech_ms, mut timed_words, mut saved, mut rewritten) = (0u64, 0u64, 0f64, 0u32);
    let mut latencies: Vec<u32> = Vec::new();
    for dictation in &delivered_dictations {
        let day = local_day(dictation);
        insights.words += dictation.words;
        insights.fixes += dictation.fixes;
        *words_by_day.entry(day).or_default() += dictation.words;
        if dictation.speech_ms > 0 {
            speech_ms += dictation.speech_ms as u64;
            timed_words += if dictation.command {
                dictation.raw.split_whitespace().count() as u64
            } else {
                dictation.words as u64
            };
        }
        saved += dictation.words as f64 / TYPING_WPM - dictation.duration_ms as f64 / 60_000.0;
        rewritten += u32::from(dictation.rewritten);
        latencies.push(dictation.total_ms);
        let local_seconds = (dictation.created_at + dictation.offset_min as i64 * 60).rem_euclid(86_400);
        insights.hours[(local_seconds / 3600) as usize] += dictation.words;
        // 1 January 1970 was a Thursday.
        insights.weekdays[(day + 3).rem_euclid(7) as usize] += dictation.words;
        let app = if dictation.app.is_empty() { "Unknown".to_string() } else { dictation.app.clone() };
        let entry: &mut (u32, u32) = apps.entry(app).or_default();
        *entry = (entry.0 + dictation.words, entry.1 + 1);
        let entry: &mut (u32, u32) = categories.entry(dictation.category.label().to_string()).or_default();
        *entry = (entry.0 + dictation.words, entry.1 + 1);
    }
    insights.dictations = delivered_dictations.len() as u32;
    insights.minutes_spoken = speech_ms as f64 / 60_000.0;
    insights.wpm = if speech_ms > 0 { (timed_words as f64 / insights.minutes_spoken).round() as u32 } else { 0 };
    insights.minutes_saved = saved.max(0.0).round() as u32;
    insights.today_words = words_by_day.get(&today).copied().unwrap_or(0);
    insights.week_words = (today - 6..=today).filter_map(|day| words_by_day.get(&day)).sum();
    insights.active_days = words_by_day.len() as u32;
    let mut current_streak = 0;
    let mut previous_day = None;
    for day in words_by_day.keys() {
        current_streak = if previous_day == Some(day - 1) { current_streak + 1 } else { 1 };
        insights.longest_streak = insights.longest_streak.max(current_streak);
        previous_day = Some(*day);
    }
    // Today not dictated yet does not break a streak that ran through yesterday.
    let anchor = if words_by_day.contains_key(&today) { today } else { today - 1 };
    insights.streak = (0..)
        .take_while(|back| words_by_day.contains_key(&(anchor - back)))
        .count() as u32;
    // Start the calendar on a Monday so it draws as whole weeks.
    let first = today - (today + 3).rem_euclid(7) - (WEEKS - 1) * 7;
    insights.days = (first..=today)
        .map(|day| {
            let words = words_by_day.get(&day).copied().unwrap_or(0);
            Day {
                date: date(day),
                words,
                band: band(words),
            }
        })
        .collect();
    insights.apps = shares(apps, insights.words, 12);
    insights.categories = shares(categories, insights.words, 8);
    latencies.sort_unstable();
    insights.median_ms = percentile(&latencies, 0.5);
    insights.p95_ms = percentile(&latencies, 0.95);
    insights.rewritten_share = rewritten as f64 / delivered_dictations.len().max(1) as f64;
    let scores: Vec<f64> = dictations
        .iter()
        .filter_map(|dictation| dictation.teacher_wer)
        .collect();
    insights.reviewed = scores.len() as u32;
    insights.teacher_agreement =
        (!scores.is_empty()).then(|| (1.0 - scores.iter().sum::<f64>() / scores.len() as f64).clamp(0.0, 1.0));
    insights
}

#[cfg(test)]
#[path = "../tests/unit/insights.rs"]
mod tests;
