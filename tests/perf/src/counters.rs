use cpu_time::ProcessTime;
use std::time::Instant;

pub struct Sample {
    wall: Instant,
    cpu_ms: f64,
}

impl Sample {
    pub fn now() -> Sample {
        Sample {
            cpu_ms: ProcessTime::try_now().map_or(0.0, |cpu| cpu.as_duration().as_secs_f64() * 1000.0),
            wall: Instant::now(),
        }
    }

    pub fn since(&self, earlier: &Sample, prefix: &str) -> Vec<(String, f64)> {
        vec![
            (
                format!("{prefix}_wall_ms"),
                self.wall.duration_since(earlier.wall).as_secs_f64() * 1000.0,
            ),
            (format!("{prefix}_cpu_ms"), self.cpu_ms - earlier.cpu_ms),
        ]
    }
}

pub fn resident_mb() -> f64 {
    memory_stats::memory_stats().map_or(0.0, |stats| stats.physical_mem as f64 / 1_048_576.0)
}
