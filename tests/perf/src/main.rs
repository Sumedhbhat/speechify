mod counters;
mod measure;
mod protocol;
mod worker;

use measure::{Plan, Side};
use speechify_core::Result;
use std::path::PathBuf;

const USAGE: &str = "usage:
  perf worker <folder>
  perf measure --side <name>=<perf program>... [--rounds N] [--warm-up N] [--models shared|separate] --scratch <folder> --out <readings.jsonl>";

fn main() {
    if let Err(error) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("perf: {error}");
        std::process::exit(1);
    }
}

fn run(arguments: &[String]) -> Result<()> {
    match arguments.split_first() {
        Some((command, [dir])) if command == "worker" => worker::run(&PathBuf::from(dir)),
        Some((command, rest)) if command == "measure" => measure::measure(&plan(rest)?),
        _ => Err(USAGE.into()),
    }
}

fn plan(arguments: &[String]) -> Result<Plan> {
    let mut plan = Plan {
        sides: Vec::new(),
        rounds: 10,
        warm_up_rounds: 2,
        scratch: PathBuf::new(),
        out: PathBuf::new(),
        separate_models: false,
    };
    for pair in arguments.chunks(2) {
        let [flag, value] = pair else { return Err(USAGE.into()) };
        match flag.as_str() {
            "--side" => {
                let (name, program) = value.split_once('=').ok_or(USAGE)?;
                plan.sides.push(Side {
                    name: name.to_string(),
                    program: PathBuf::from(program),
                });
            }
            "--rounds" => plan.rounds = value.parse()?,
            "--warm-up" => plan.warm_up_rounds = value.parse()?,
            "--scratch" => plan.scratch = PathBuf::from(value),
            "--out" => plan.out = PathBuf::from(value),
            "--models" => plan.separate_models = value == "separate",
            _ => return Err(USAGE.into()),
        }
    }
    if plan.sides.is_empty() || plan.out.as_os_str().is_empty() || plan.scratch.as_os_str().is_empty() {
        return Err(USAGE.into());
    }
    Ok(plan)
}
