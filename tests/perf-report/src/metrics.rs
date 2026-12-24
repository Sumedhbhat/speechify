#[derive(Clone, Copy)]
pub enum Unit {
    Milliseconds,
    Megabytes,
}

pub struct Metric {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: Unit,
    pub floor: f64,
    pub margin: f64,
}

pub const METRICS: [Metric; 6] = [
    Metric {
        key: "release_ms",
        label: "Key release to pasted text",
        unit: Unit::Milliseconds,
        floor: 20.0,
        margin: 0.05,
    },
    Metric {
        key: "dictation_cpu_ms",
        label: "CPU time per dictation",
        unit: Unit::Milliseconds,
        floor: 20.0,
        margin: 0.05,
    },
    Metric {
        key: "polish_ms",
        label: "Polish step",
        unit: Unit::Milliseconds,
        floor: 0.1,
        margin: 0.05,
    },
    Metric {
        key: "start_wall_ms",
        label: "Start, until ready to dictate",
        unit: Unit::Milliseconds,
        floor: 20.0,
        margin: 0.05,
    },
    Metric {
        key: "load_wall_ms",
        label: "Speech model load",
        unit: Unit::Milliseconds,
        floor: 20.0,
        margin: 0.05,
    },
    Metric {
        key: "memory_mb",
        label: "Memory after dictating",
        unit: Unit::Megabytes,
        floor: 5.0,
        margin: 0.05,
    },
];

pub fn show(unit: Unit, value: f64) -> String {
    match unit {
        Unit::Milliseconds if value >= 10_000.0 => format!("{:.1} s", value / 1000.0),
        Unit::Milliseconds if value >= 10.0 => format!("{value:.0} ms"),
        Unit::Milliseconds => format!("{value:.1} ms"),
        Unit::Megabytes => format!("{value:.0} MB"),
    }
}
