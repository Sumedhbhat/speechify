use serde::Deserialize;
use serde_json::{Map, Value};
use speechify_application::library::Library;
use speechify_core::store::{Clock, Dictation, Store};
use speechify_core::Result;
use std::path::Path;
use std::process::ExitCode;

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
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [data_dir, fixture] = args.as_slice() else {
        eprintln!("usage: seed <data-dir> <fixture.json>");
        return ExitCode::from(2);
    };
    let result = std::fs::read_to_string(fixture)
        .map_err(|e| format!("{fixture}: {e}"))
        .and_then(|text| seed(Path::new(data_dir), &text, local_clock()));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("seed: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Clock = Clock {
        now: 1_800_000_000,
        offset_min: 330,
    };

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("speechify-e2e-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn seeds_the_fixture_the_tests_use() {
        let dir = scratch("fixture");
        let fixture = include_str!("../fixtures/library.json");
        seed(&dir, fixture, NOW).unwrap();
        let store = Store::open(&dir.join("speechify.db")).unwrap();
        let expected: Value = serde_json::from_str(fixture).unwrap();
        let count = |key: &str| expected[key].as_array().unwrap().len();
        assert_eq!(store.all().unwrap().len(), count("dictations"));
        assert_eq!(store.dictionary().unwrap().len(), count("words"));
        assert_eq!(store.suggestions().unwrap().len(), count("suggestions"));
        assert_eq!(store.snippets().unwrap().len(), count("snippets"));
        assert_eq!(store.notes().unwrap().len(), count("notes"));
        let newest = store.last().unwrap();
        assert_eq!(newest.created_at, NOW.now - 4 * 60);
        assert_eq!(newest.offset_min, 330);
        assert!(!store.settings().rewrite.enabled);
        assert_eq!(store.all().unwrap().iter().filter(|d| d.flagged).count(), 1);
    }

    #[test]
    fn refuses_fields_the_app_does_not_store() {
        let dir = scratch("unknown");
        let typo = r#"{"dictations": [{"minutes_ago": 1, "txt": "hello"}]}"#;
        assert_eq!(
            seed(&dir, typo, NOW).unwrap_err(),
            "dictation.txt is not a field the app stores"
        );
        let nested = r#"{"settings": {"rewrite": {"enabeld": false}}}"#;
        assert_eq!(
            seed(&dir, nested, NOW).unwrap_err(),
            "settings.rewrite.enabeld is not a field the app stores"
        );
        assert_eq!(
            seed(&dir, r#"{"dictations": [{"minutes_ago": 1, "teacher_wer": 0.5}]}"#, NOW).unwrap_err(),
            "dictation.teacher_wer is set by the app and cannot be seeded"
        );
        assert!(seed(&dir, r#"{"dictations": [{"text": "hi"}]}"#, NOW)
            .unwrap_err()
            .contains("minutes_ago"));
        assert!(seed(&dir, r#"{"note": []}"#, NOW).unwrap_err().starts_with("fixture:"));
    }
}
