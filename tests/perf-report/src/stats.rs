const RESAMPLES: usize = 10_000;
const SEED: u64 = 0x5eed_5eed_5eed_5eed;

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Interval {
    pub estimate: f64,
    pub low: f64,
    pub high: f64,
}

struct SplitMix(u64);

impl SplitMix {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        usize::try_from(mixed % bound as u64).unwrap_or(0)
    }
}

pub fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    if sorted.is_empty() {
        f64::NAN
    } else if sorted.len() % 2 == 1 {
        sorted[middle]
    } else {
        f64::midpoint(sorted[middle - 1], sorted[middle])
    }
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn estimate(rounds: &[&[f64]]) -> f64 {
    let per_round: Vec<f64> = rounds.iter().map(|round| mean(round)).collect();
    median(&per_round)
}

pub fn ratio_interval(rounds: &[Vec<f64>], level: f64) -> Option<Interval> {
    if rounds.len() < 2 || rounds.iter().any(Vec::is_empty) {
        return None;
    }
    let all: Vec<&[f64]> = rounds.iter().map(Vec::as_slice).collect();
    let mut random = SplitMix(SEED);
    let mut resampled: Vec<f64> = (0..RESAMPLES)
        .map(|_| {
            let drawn: Vec<&[f64]> = (0..all.len()).map(|_| all[random.below(all.len())]).collect();
            estimate(&drawn)
        })
        .collect();
    resampled.sort_by(f64::total_cmp);
    let at = |quantile: f64| resampled[((quantile * RESAMPLES as f64) as usize).min(RESAMPLES - 1)];
    Some(Interval {
        estimate: estimate(&all).exp(),
        low: at((1.0 - level) / 2.0).exp(),
        high: at(f64::midpoint(1.0, level)).exp(),
    })
}
