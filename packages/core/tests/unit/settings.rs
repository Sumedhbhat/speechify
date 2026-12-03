use super::*;

#[test]
fn partial_files_fill_in_defaults() {
    let settings: Settings = serde_json::from_str(r#"{"rewrite":{"model":"qwen3:4b"},"sounds":false}"#).unwrap();
    assert_eq!(settings.rewrite.model, "qwen3:4b");
    assert_eq!(settings.rewrite.timeout_ms, 6000);
    assert!(!settings.rewrite.use_custom_prompt);
    assert!(settings.rewrite.custom_prompt.is_empty());
    assert!(!settings.sounds);
    assert_eq!(settings.hotkeys, Hotkeys::default());
    assert_eq!(settings.styles.personal, Style::Casual);
    assert_eq!(settings.teacher.hour, 2);
    assert_eq!(settings.speech.language, "en");
}

#[test]
fn round_trips() {
    let mut settings = Settings::default();
    settings.rewrite.use_custom_prompt = true;
    settings.rewrite.custom_prompt = "Use a friendly tone.\nReturn only the revised text.".into();
    let json = serde_json::to_string(&settings).unwrap();
    assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
    assert!(json.contains(r#""spelling":"indian""#));
}

#[test]
fn model_choices_saved_by_older_versions_are_ignored() {
    let old = r#"{"speech":{"model":"whisper-small","streaming":true,"streaming_model":"x","language":"de"},"teacher":{"speech_model":"whisper-small","hour":4}}"#;
    let settings: Settings = serde_json::from_str(old).unwrap();
    assert_eq!((settings.speech.language.as_str(), settings.teacher.hour), ("de", 4));
    assert!(!serde_json::to_string(&settings).unwrap().contains("whisper-small"));
}
