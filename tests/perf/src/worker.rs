use crate::counters::{Sample, resident_mb};
use crate::protocol;
use serde_json::{Map, Value, json};
use speechify_core::{ModelFile, Recognizer, Result, Settings};
use speechify_harness::{Backend, Clip, LanguageModel, Seed};
use std::io::BufRead;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(120);

pub fn run(dir: &Path) -> Result<()> {
    let began = Sample::now();
    let seed = Seed {
        settings: Some(Settings {
            polish: true,
            ..Settings::default()
        }),
        language_model: Some(LanguageModel::default()),
        ..Seed::default()
    };
    Backend::serve(&seed, dir, move |backend| {
        let outcome = serve(&backend, &began);
        if let Err(error) = &outcome {
            eprintln!("perf worker: {error}");
        }
        std::process::exit(i32::from(outcome.is_err()));
    })
}

fn serve(backend: &Backend, began: &Sample) -> Result<()> {
    let events = backend.events();
    wait_until_ready(backend, &events)?;
    eprintln!("perf worker: {}", crate::counters::hardware_status());
    let readings: Map<String, Value> = Sample::now().since(began, "start").into_iter().map(entry).collect();
    protocol::send(&readings);
    let mut most_resident = resident_mb();
    for command in std::io::stdin().lock().lines() {
        let command = command?;
        match command.split_once(' ') {
            Some(("dictate", clip)) => {
                let clip = Clip::named(clip).ok_or_else(|| format!("there is no clip {clip}"))?;
                protocol::send(&dictate(backend, &events, &clip)?);
                most_resident = most_resident.max(resident_mb());
            }
            _ if command == "quit" => return quit(most_resident),
            _ => return Err(format!("unknown command {command}").into()),
        }
    }
    Ok(())
}

fn entry((metric, value): (String, f64)) -> (String, Value) {
    (metric, json!(value))
}

fn kind(payload: &str) -> Option<(String, Value)> {
    let numbered: Value = serde_json::from_str(payload).ok()?;
    let event = numbered.get("event")?;
    let kind = event.get("kind")?.as_str()?.to_string();
    Some((kind, event.get("data").cloned().unwrap_or(Value::Null)))
}

fn wait_until_ready(backend: &Backend, events: &Receiver<String>) -> Result<()> {
    let ready = |snapshot: &Value| {
        snapshot["events"]
            .as_array()
            .is_some_and(|events| events.iter().any(|event| event["kind"] == "Ready"))
    };
    let deadline = Instant::now() + PATIENCE;
    while !backend
        .invoke("main", "replay", json!({}))
        .is_ok_and(|snapshot| ready(&snapshot))
    {
        let left = deadline.saturating_duration_since(Instant::now());
        match events.recv_timeout(left.min(Duration::from_millis(50))) {
            Ok(payload) => match kind(&payload) {
                Some((kind, data)) if kind == "Failed" => return Err(format!("the app failed: {data}").into()),
                Some((kind, _)) if kind == "Ready" => return Ok(()),
                _ => {}
            },
            Err(RecvTimeoutError::Timeout) if !left.is_zero() => {}
            Err(_) => return Err("the app never became ready".into()),
        }
    }
    Ok(())
}

fn dictate(backend: &Backend, events: &Receiver<String>, clip: &Clip) -> Result<Map<String, Value>> {
    while events.try_recv().is_ok() {}
    let before = Sample::now();
    backend.press();
    backend.speak(clip)?;
    backend.release();
    let timing = loop {
        let payload = events
            .recv_timeout(PATIENCE)
            .map_err(|_| "no dictation timing arrived")?;
        match kind(&payload) {
            Some((kind, data)) if kind == "Timed" => break data,
            Some((kind, data)) if kind == "Failed" || kind == "Unpolished" => {
                return Err(format!("the dictation went wrong: {kind} {data}").into());
            }
            _ => {}
        }
    };
    let mut readings: Map<String, Value> = Sample::now()
        .since(&before, "dictation")
        .into_iter()
        .map(entry)
        .collect();
    for (field, metric) in [
        ("totalMs", "release_ms"),
        ("recognitionMs", "finish_ms"),
        ("polishMs", "polish_ms"),
    ] {
        readings.insert(metric.into(), timing[field].clone());
    }
    Ok(readings)
}

const LOADS: usize = 3;

fn quit(most_resident: f64) -> Result<()> {
    let model = ModelFile::reference();
    let path = speechify_harness::model::folder().join(&model.file);
    let mut fastest: Option<Map<String, Value>> = None;
    for _ in 0..LOADS {
        let before = Sample::now();
        drop(Recognizer::load(&path)?);
        let load: Map<String, Value> = Sample::now().since(&before, "load").into_iter().map(entry).collect();
        let wall = |readings: &Map<String, Value>| readings["load_wall_ms"].as_f64().unwrap_or(f64::INFINITY);
        if fastest.as_ref().is_none_or(|best| wall(&load) < wall(best)) {
            fastest = Some(load);
        }
    }
    let mut readings = fastest.unwrap_or_default();
    readings.insert("memory_mb".into(), json!(most_resident));
    protocol::send(&readings);
    Ok(())
}
