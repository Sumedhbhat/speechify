use super::*;

#[test]
fn a_cold_model_reports_availability_and_a_live_piece_prevents_release() {
    let status = Arc::new(Mutex::new(SpeechStatus::default()));
    let mut models = Models::new(PathBuf::new(), PathBuf::from("missing-models"), status.clone());
    let mut settings = Settings::default();
    models.standby(&settings);
    assert!(!status.lock().unwrap().ready);
    assert!(status.lock().unwrap().error.contains("not downloaded"));

    settings.speech.remote_url = "http://127.0.0.1:9999".into();
    models.standby(&settings);
    let cold = status.lock().unwrap().clone();
    assert!(cold.ready && cold.error.is_empty() && cold.device.is_empty());

    models.preload(&settings);
    let piece = models.everyday(&settings).unwrap().0.share().unwrap();
    assert!(!models.release());
    assert!(!status.lock().unwrap().device.is_empty());
    drop(piece);
    assert!(models.release());
    let released = status.lock().unwrap().clone();
    assert!(released.ready && released.device.is_empty() && released.error.is_empty());
}
