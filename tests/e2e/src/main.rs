use serde::Deserialize;
use serde_json::{Map, Value};
use speechify_application::library::Library;
use speechify_core::store::{Clock, Dictation, Store};
use speechify_core::Result;
use std::path::Path;
use std::process::ExitCode;

mod invoke;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    #[serde(default)]
    settings: Map<String, Value>,
    #[serde(default)]
    dictations: Vec<Map<String, Value>>,
    #[serde(default)]
    words: Vec<Word>,
    #[serde(default)]
    suggestions: Vec<Suggested>,
    #[serde(default)]
    snippets: Vec<Snippet>,
    #[serde(default)]
    notes: Vec<Note>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Word {
    #[serde(default)]
    heard: String,
    term: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suggested {
    heard: String,
    term: String,
    count: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snippet {
    trigger: String,
    expansion: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Note {
    title: String,
    body: String,
}

fn local_clock() -> Clock {
    let now = chrono::Local::now();
    Clock {
        now: now.timestamp(),
        offset_min: now.offset().local_minus_utc() / 60,
    }
}

fn overlay(base: &mut Value, changes: &Map<String, Value>, path: &str) -> Result<()> {
    for (key, change) in changes {
        let at = format!("{path}.{key}");
        let slot = base
            .get_mut(key)
            .ok_or_else(|| format!("{at} is not a field the app stores"))?;
        match change {
            Value::Object(inner) if slot.is_object() => overlay(slot, inner, &at)?,
            _ => *slot = change.clone(),
        }
    }
    Ok(())
}

const NOT_SEEDABLE: [&str; 6] = [
    "id",
    "edited",
    "teacher_raw",
    "teacher_text",
    "teacher_wer",
    "reviewed_at",
];

fn dictation(mut fields: Map<String, Value>, clock: Clock) -> Result<Dictation> {
    if let Some(field) = NOT_SEEDABLE.iter().find(|field| fields.contains_key(**field)) {
        return Err(format!("dictation.{field} is set by the app and cannot be seeded"));
    }
    let minutes_ago = fields
        .remove("minutes_ago")
        .and_then(|value| value.as_i64())
        .ok_or("every dictation needs minutes_ago")?;
    let mut value = serde_json::to_value(Dictation {
        created_at: clock.now - minutes_ago * 60,
        offset_min: clock.offset_min,
        ..Dictation::default()
    })
    .map_err(|e| e.to_string())?;
    overlay(&mut value, &fields, "dictation")?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}

fn seed(data_dir: &Path, fixture: &str, clock: Clock) -> Result<()> {
    let fixture: Fixture = serde_json::from_str(fixture).map_err(|e| format!("fixture: {e}"))?;
    let store = Store::open(&Library::open(data_dir, local_clock)?.database())?;

    let mut settings = serde_json::to_value(store.settings()).map_err(|e| e.to_string())?;
    overlay(&mut settings, &fixture.settings, "settings")?;
    store.save_settings(&serde_json::from_value(settings).map_err(|e| e.to_string())?)?;

    let mut dictations = fixture
        .dictations
        .into_iter()
        .map(|fields| dictation(fields, clock))
        .collect::<Result<Vec<_>>>()?;
    dictations.sort_by_key(|dictation| dictation.created_at);
    for dictation in &dictations {
        let id = store.add_dictation(dictation)?;
        if dictation.flagged {
            store.set_flagged(id, true)?;
        }
    }
    for word in &fixture.words {
        store.add_word(&word.heard, &word.term, "manual", clock)?;
    }
    for suggestion in &fixture.suggestions {
        store.suggest(&suggestion.heard, &suggestion.term, suggestion.count)?;
    }
    for snippet in &fixture.snippets {
        store.save_snippet(None, &snippet.trigger, &snippet.expansion)?;
    }
    for note in &fixture.notes {
        store.save_note(None, &note.title, &note.body, clock)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = match arguments.as_slice() {
        [data_dir, fixture] => std::fs::read_to_string(fixture)
            .map_err(|e| format!("{fixture}: {e}"))
            .and_then(|text| seed(Path::new(data_dir), &text, local_clock())),
        [mode, data_dir, request] if mode == "invoke" => run_command(Path::new(data_dir), request),
        _ => {
            eprintln!("usage: seed <data-dir> <fixture.json> | seed invoke <data-dir> <command-json>");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("seed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_command(data_dir: &Path, request: &str) -> Result<()> {
    let command: invoke::Command = serde_json::from_str(request).map_err(|error| error.to_string())?;
    let library = Library::open(data_dir, local_clock)?;
    let reply = match command.execute(&library) {
        Ok(value) => serde_json::json!({ "value": value }),
        Err(error) => serde_json::json!({ "error": error }),
    };
    println!("{reply}");
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/seed.rs"]
mod tests;
