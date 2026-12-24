use crate::protocol;
use serde_json::{Map, Value};
use speechify_core::Result;
use speechify_harness::{Clip, model};
use speechify_perf_report::Reading;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader, Lines, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub struct Side {
    pub name: String,
    pub program: PathBuf,
}

pub struct Plan {
    pub sides: Vec<Side>,
    pub rounds: usize,
    pub warm_up_rounds: usize,
    pub scratch: PathBuf,
    pub out: PathBuf,
}

pub const START: &str = "start";
pub const QUIT: &str = "quit";

struct Worker {
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Worker {
    fn spawn(side: &Side, dir: &Path) -> Result<(Worker, Map<String, Value>)> {
        let mut child = Command::new(&side.program)
            .arg("worker")
            .arg(dir)
            .env(model::FOLDER, model::folder())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| format!("{} didn't start: {error}", side.program.display()))?;
        let stdin = child.stdin.take().ok_or("no worker stdin")?;
        let lines = BufReader::new(child.stdout.take().ok_or("no worker stdout")?).lines();
        let mut worker = Worker { child, stdin, lines };
        let started = worker.answer()?;
        Ok((worker, started))
    }

    fn answer(&mut self) -> Result<Map<String, Value>> {
        for line in self.lines.by_ref() {
            if let Some(readings) = protocol::parse(&line?) {
                return Ok(readings);
            }
        }
        Err(format!("the worker stopped: {:?}", self.child.wait()?).into())
    }

    fn ask(&mut self, command: &str) -> Result<Map<String, Value>> {
        writeln!(self.stdin, "{command}")?;
        self.stdin.flush()?;
        self.answer()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn order(sides: usize, slot: usize) -> Vec<usize> {
    let turned: Vec<usize> = (0..sides).map(|at| (at + slot / 2) % sides).collect();
    if slot.is_multiple_of(2) { turned } else { turned.into_iter().rev().collect() }
}

struct Recorder {
    file: File,
    round: Option<usize>,
    slot: usize,
}

impl Recorder {
    fn record(&mut self, side: &Side, item: &str, readings: &Map<String, Value>) -> Result<()> {
        let Some(round) = self.round else { return Ok(()) };
        for (metric, value) in readings {
            let Some(value) = value.as_f64() else { continue };
            let reading = Reading {
                side: side.name.clone(),
                round,
                slot: self.slot,
                item: item.to_string(),
                metric: metric.clone(),
                value,
            };
            writeln!(self.file, "{}", serde_json::to_string(&reading)?)?;
        }
        self.file.flush()?;
        Ok(())
    }
}

struct Session<'a> {
    plan: &'a Plan,
    workers: Vec<Option<Worker>>,
    dropped: BTreeSet<usize>,
    recorder: Recorder,
}

impl Session<'_> {
    fn step(
        &mut self,
        side: usize,
        item: &str,
        step: impl FnOnce(&mut Option<Worker>) -> Result<Map<String, Value>>,
    ) -> Result<()> {
        if self.dropped.contains(&side) {
            return Ok(());
        }
        match step(&mut self.workers[side]) {
            Ok(readings) => self.recorder.record(&self.plan.sides[side], item, &readings),
            Err(error) => {
                eprintln!("perf: dropping {}: {error}", self.plan.sides[side].name);
                self.workers[side] = None;
                self.dropped.insert(side);
                Ok(())
            }
        }
    }

    fn round(&mut self, round: usize, clips: &[String]) -> Result<()> {
        let sides = self.plan.sides.len();
        self.recorder.round = round.checked_sub(self.plan.warm_up_rounds);
        for side in order(sides, round) {
            let dir = self
                .plan
                .scratch
                .join(format!("{}-{round}", self.plan.sides[side].name));
            let program = &self.plan.sides[side];
            self.step(side, START, |worker| {
                let (spawned, started) = Worker::spawn(program, &dir)?;
                *worker = Some(spawned);
                Ok(started)
            })?;
        }
        let warm_up = clips.first().ok_or("there are no clips")?;
        for (index, clip) in std::iter::once(warm_up).chain(clips).enumerate() {
            let item = if index == 0 { "warm-up" } else { clip.trim_end_matches(".wav") };
            let command = format!("dictate {clip}");
            for side in order(sides, self.recorder.slot) {
                self.step(side, item, |worker| worker.as_mut().ok_or("no worker")?.ask(&command))?;
            }
            self.recorder.slot += 1;
        }
        for side in order(sides, round) {
            self.step(side, QUIT, |worker| worker.as_mut().ok_or("no worker")?.ask(QUIT))?;
            self.workers[side] = None;
        }
        if self.dropped.len() == sides {
            return Err("every side failed".into());
        }
        Ok(())
    }
}

pub fn measure(plan: &Plan) -> Result<()> {
    let clips: Vec<String> = Clip::all()
        .into_iter()
        .filter_map(|clip| Some(Path::new(&clip.audio).file_name()?.to_str()?.to_string()))
        .collect();
    let mut session = Session {
        plan,
        workers: plan.sides.iter().map(|_| None).collect(),
        dropped: BTreeSet::new(),
        recorder: Recorder {
            file: File::create(&plan.out)?,
            round: None,
            slot: 0,
        },
    };
    for round in 0..plan.warm_up_rounds + plan.rounds {
        session.round(round, &clips)?;
    }
    Ok(())
}
