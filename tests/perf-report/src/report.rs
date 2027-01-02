use crate::Reading;
use crate::metrics::{METRICS, Metric, show};
use crate::stats::{Interval, median, ratio_interval};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::io::BufRead;
use std::path::PathBuf;

pub const LEVEL: f64 = 0.95;

pub struct Options {
    pub columns: Vec<(String, PathBuf)>,
    pub base: String,
    pub head: String,
    pub title: String,
    pub markdown: PathBuf,
    pub json: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    Worse,
    Better,
    Unchanged,
    Incomplete,
    HeadOnly,
}

#[derive(Serialize)]
pub struct Cell {
    pub head: f64,
    pub base: Option<f64>,
    pub interval: Option<Interval>,
    pub verdict: Verdict,
}

type Rounds = BTreeMap<usize, BTreeMap<String, f64>>;

pub fn read(path: &PathBuf) -> crate::Result<Vec<Reading>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => std::io::BufReader::new(file),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("{}: {error}", path.display()).into()),
    };
    let mut readings = Vec::new();
    for line in file.lines() {
        let in_file = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let line = line.map_err(|error| in_file(&error))?;
        let reading: Reading = serde_json::from_str(&line).map_err(|error| in_file(&error))?;
        if reading.item != "warm-up" {
            readings.push(reading);
        }
    }
    Ok(readings)
}

fn rounds(readings: &[Reading], metric: &str, side: &str) -> Rounds {
    let mut rounds = Rounds::new();
    for reading in readings
        .iter()
        .filter(|reading| reading.metric == metric && reading.side == side)
    {
        rounds
            .entry(reading.round)
            .or_default()
            .insert(reading.item.clone(), reading.value);
    }
    rounds
}

fn typical(rounds: &Rounds) -> Option<f64> {
    let per_round: Vec<f64> = rounds
        .values()
        .map(|items| items.values().sum::<f64>() / items.len() as f64)
        .collect();
    (!per_round.is_empty()).then(|| median(&per_round))
}

fn log_ratios(base: &Rounds, head: &Rounds) -> Vec<Vec<f64>> {
    base.iter()
        .filter_map(|(round, before)| {
            let after = head.get(round)?;
            let ratios: Vec<f64> = before
                .iter()
                .filter_map(|(item, was)| {
                    let now = after.get(item)?;
                    (*was > 0.0 && *now > 0.0).then(|| (now / was).ln())
                })
                .collect();
            (!ratios.is_empty()).then_some(ratios)
        })
        .collect()
}

pub fn judge(readings: &[Reading], metric: &Metric, base: &str, head: &str) -> Option<Cell> {
    let after = rounds(readings, metric.key, head);
    let head_value = typical(&after)?;
    let before = rounds(readings, metric.key, base);
    let Some(base_value) = typical(&before) else {
        return Some(Cell {
            head: head_value,
            base: None,
            interval: None,
            verdict: Verdict::HeadOnly,
        });
    };
    let interval = ratio_interval(&log_ratios(&before, &after), LEVEL);
    let beyond_floor = (head_value - base_value).abs() > metric.floor;
    let verdict = match interval {
        Some(range) if beyond_floor && range.low > 1.0 + metric.margin => Verdict::Worse,
        Some(range) if beyond_floor && range.high < 1.0 - metric.margin => Verdict::Better,
        Some(_) => Verdict::Unchanged,
        None => Verdict::Incomplete,
    };
    Some(Cell {
        head: head_value,
        base: Some(base_value),
        interval,
        verdict,
    })
}

fn cell_text(metric: &Metric, cell: &Cell) -> String {
    let now = show(metric.unit, cell.head);
    let Some(base) = cell.base else {
        return now;
    };
    let Some(interval) = cell.interval else {
        return format!(
            "{now} (base {}), too few paired rounds to judge",
            show(metric.unit, base)
        );
    };
    let mark = match cell.verdict {
        Verdict::Worse => " ⚠️",
        Verdict::Better => " 🟢",
        _ => "",
    };
    format!(
        "{now} (base {}) {:+.1}%{mark}",
        show(metric.unit, base),
        (interval.estimate - 1.0) * 100.0
    )
}

pub fn report(options: &Options) -> crate::Result<bool> {
    let mut table: Vec<(String, BTreeMap<&str, Cell>)> = Vec::new();
    for (os, path) in &options.columns {
        let readings = read(path)?;
        let cells: BTreeMap<&str, Cell> = METRICS
            .iter()
            .filter_map(|metric| Some((metric.key, judge(&readings, metric, &options.base, &options.head)?)))
            .collect();
        table.push((os.clone(), cells));
    }
    let mut markdown = format!("## {}\n\n|", options.title);
    for (os, _) in &table {
        write!(markdown, " | {os}")?;
    }
    markdown.push_str(" |\n| ---");
    markdown.push_str(&" | ---:".repeat(table.len()));
    markdown.push_str(" |\n");
    for metric in &METRICS {
        if table.iter().all(|(_, cells)| !cells.contains_key(metric.key)) {
            continue;
        }
        write!(markdown, "| {}", metric.label)?;
        for (_, cells) in &table {
            let text = cells
                .get(metric.key)
                .map_or_else(|| "not measured".to_string(), |cell| cell_text(metric, cell));
            write!(markdown, " | {text}")?;
        }
        markdown.push_str(" |\n");
    }
    std::fs::write(&options.markdown, markdown)?;
    let worse = table.iter().any(|(_, cells)| {
        cells
            .values()
            .any(|cell| matches!(cell.verdict, Verdict::Worse | Verdict::Incomplete))
    });
    if let Some(path) = &options.json {
        let json: Map<String, Value> = table.iter().map(|(os, cells)| (os.clone(), json!(cells))).collect();
        std::fs::write(path, serde_json::to_string_pretty(&json)?)?;
    }
    Ok(worse)
}
