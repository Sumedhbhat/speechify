use cpu_time::ProcessTime;
use std::time::Instant;

pub struct Sample {
    wall: Instant,
    cpu_ms: f64,
    hardware: Option<Hardware>,
}

#[derive(Clone, Copy)]
struct Hardware {
    instructions: u64,
    cycles: u64,
}

impl Sample {
    pub fn now() -> Sample {
        Sample {
            hardware: hardware(),
            cpu_ms: ProcessTime::try_now().map_or(0.0, |cpu| cpu.as_duration().as_secs_f64() * 1000.0),
            wall: Instant::now(),
        }
    }

    pub fn since(&self, earlier: &Sample, prefix: &str) -> Vec<(String, f64)> {
        let mut readings = vec![
            (
                format!("{prefix}_wall_ms"),
                self.wall.duration_since(earlier.wall).as_secs_f64() * 1000.0,
            ),
            (format!("{prefix}_cpu_ms"), self.cpu_ms - earlier.cpu_ms),
        ];
        if let (Some(now), Some(then)) = (self.hardware, earlier.hardware) {
            readings.push((
                format!("{prefix}_instructions"),
                now.instructions.saturating_sub(then.instructions) as f64,
            ));
            readings.push((
                format!("{prefix}_cycles"),
                now.cycles.saturating_sub(then.cycles) as f64,
            ));
        }
        readings
    }
}

pub fn resident_mb() -> f64 {
    memory_stats::memory_stats().map_or(0.0, |stats| stats.physical_mem as f64 / 1_048_576.0)
}

#[cfg(target_os = "macos")]
pub fn hardware_status() -> String {
    use libproc::libproc::pid_rusage::{RUsageInfoV4, pidrusage};
    let pid = i32::try_from(std::process::id()).unwrap_or_default();
    match pidrusage::<RUsageInfoV4>(pid) {
        Ok(usage) => format!("instructions {} cycles {}", usage.ri_instructions, usage.ri_cycles),
        Err(error) => format!("proc_pid_rusage failed: {error}"),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn hardware_status() -> String {
    "no hardware counters on this system".to_string()
}

#[cfg(target_os = "macos")]
fn hardware() -> Option<Hardware> {
    use libproc::libproc::pid_rusage::{RUsageInfoV4, pidrusage};
    let pid = i32::try_from(std::process::id()).ok()?;
    let usage = pidrusage::<RUsageInfoV4>(pid).ok()?;
    (usage.ri_instructions > 0).then_some(Hardware {
        instructions: usage.ri_instructions,
        cycles: usage.ri_cycles,
    })
}

#[cfg(not(target_os = "macos"))]
fn hardware() -> Option<Hardware> {
    None
}
