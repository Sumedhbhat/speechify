use speechify_core::asr::{Hint, Recognizer, Streamed, NOT_STREAMING};
use speechify_core::native::*;
use std::path::PathBuf;
use transcribe_cpp::CancelToken;

fn fixture() -> Option<(PathBuf, PathBuf)> {
    let found = std::env::var_os("SPEECHIFY_TEST_DETECTOR")
        .zip(std::env::var_os("SPEECHIFY_TEST_MODEL"))
        .map(|(a, b)| (PathBuf::from(a), PathBuf::from(b)));
    assert!(
        found.is_some() || std::env::var_os("SPEECHIFY_REQUIRE_NATIVE").is_none(),
        "native fixture missing"
    );
    found
}

#[test]
fn speech_errors_read_like_sentences() {
    use transcribe_cpp::Error::*;
    for (error, word) in [
        (ModelFileNotFound(String::new()), "missing"),
        (ModelLoad(String::new()), "damaged"),
        (OutOfMemory(String::new()), "memory"),
        (Backend(String::new()), "graphics driver"),
        (InputTooLong(String::new()), "too long"),
        (Other("unknown".into()), "unknown"),
    ] {
        assert!(explain(error).contains(word));
    }
}

#[test]
fn the_linked_engine_matches_the_bindings_and_device_choices() {
    use transcribe_cpp::Backend;
    assert_eq!(transcribe_cpp::version(), transcribe_cpp::compiled_version());
    assert_eq!(backend("auto"), Backend::Auto);
    assert_eq!(backend("metal"), Backend::Metal);
    assert_eq!(backend("cuda"), Backend::Cuda);
    assert_eq!(backend("vulkan"), Backend::Vulkan);
    assert!(trusted("vulkan NVIDIA GeForce RTX 4060") && !trusted("metal Apple Paravirtual device"));
}

#[test]
fn gpu_selection_requires_a_restart_after_cpu_only_registration() {
    use transcribe_cpp::BackendMask;
    assert!(check_device("vulkan", BackendMask::CPU)
        .unwrap_err()
        .contains("Restart"));
    assert!(check_device("cpu", BackendMask::ALL).is_ok());
    assert!(check_device("auto", BackendMask::ALL).is_ok());
}

#[test]
fn recognition_requests_punctuation_only_when_supported() {
    use transcribe_cpp::Pnc;
    assert_eq!(Engine::run_options(&[], "", true).unwrap().pnc, Pnc::On);
    assert_eq!(Engine::run_options(&[], "", false).unwrap().pnc, Pnc::Default);
}

#[test]
fn a_truncated_stream_must_not_be_pasted() {
    let partial = Streamed {
        full: "unfinished".to_string(),
        ..Streamed::default()
    };
    assert!(complete(partial, true).unwrap_err().contains("too long"));
}

#[test]
fn transcribes_speech_on_the_cpu() {
    let Some((_, model)) = fixture() else { return };
    let mut engine = Engine::open(&model, "cpu").unwrap();
    assert!(engine.device().starts_with("cpu"), "{}", engine.device());
    assert_eq!(engine.name(), model.file_stem().unwrap().to_string_lossy());
    assert!(engine.supports_vocabulary());
    let audio = speechify_core::audio::decode_wav(include_bytes!("../fixtures/jfk.wav")).unwrap();
    let terms = vec!["Americans".to_string()];
    let text = engine
        .transcribe(
            &audio,
            &Hint {
                language: "en",
                vocabulary: &terms,
                previous: "",
            },
        )
        .unwrap()
        .to_lowercase();
    assert!(text.contains("ask not what your country can do for you"), "{text}");
    assert!(engine.heard().is_empty());
    engine.transcribe(&vec![0.0; 16_000], &Hint::default()).unwrap();
    let stopped = CancelToken::new();
    stopped.cancel();
    assert_eq!(
        engine.transcribe_until(&audio, &Hint::default(), &stopped).unwrap_err(),
        "Recognition was stopped"
    );
    assert!(engine
        .transcribe(&audio, &Hint::default())
        .unwrap()
        .to_lowercase()
        .contains("country"));
    let fallback = Engine::open_if(&model, "cpu", |_| false).unwrap();
    assert!(fallback.device().starts_with("cpu"));

    assert!(Engine::open(&model.with_extension("missing"), "cpu")
        .err()
        .unwrap()
        .contains("missing"));
    let junk = speechify_core::testing::temp_dir("native").join("junk.gguf");
    std::fs::write(&junk, b"not a model").unwrap();
    assert!(Engine::open(&junk, "cpu").is_err());
}

#[test]
fn the_voice_detector_keeps_quiet_speech_and_ignores_hiss() {
    let Some((detector_path, model)) = fixture() else { return };
    let mut detector = Detector::open(&detector_path, "cpu").unwrap();
    let speech = speechify_core::audio::decode_wav(include_bytes!("../fixtures/jfk.wav")).unwrap();
    let how = speechify_core::audio::DETECTION;
    let regions = detector.speech(&speech, &how).unwrap();
    assert!(!regions.is_empty() && regions.iter().all(|r| r.start < r.end && r.end <= speech.len()));
    assert!(detector.speech(&vec![0.0; 32_000], &how).unwrap().is_empty());
    assert!(detector.speech(&[], &how).unwrap().is_empty());
    assert!(detector.speech(&[f32::NAN; 600], &how).is_err());
    let not_a_detector = Detector::open(&model, "cpu").err().unwrap();
    assert_eq!(not_a_detector, "That file is not a voice-detection model");
    assert!(Detector::open(&model.with_extension("missing"), "cpu").is_err());

    let engine = Engine::open(&model, "cpu").unwrap();
    let mut plain = Engine::open(&model, "cpu").unwrap();
    assert!(plain.detect(&speech, 0.35).is_none());
    let mut engine = engine.with_detector(detector);
    let hiss = speechify_core::testing::hiss(speech.len(), 0.0005);
    let quiet: Vec<f32> = speech.iter().zip(&hiss).map(|(s, n)| s * 0.003 + n).collect();
    let found = speechify_core::asr::isolate(&mut engine, &quiet).unwrap();
    assert!(found.speech_ms > 6000, "only {} ms of speech found", found.speech_ms);
    let hint = Hint {
        language: "en",
        vocabulary: &[],
        previous: "",
    };
    let text = engine.transcribe(&found.samples, &hint).unwrap().to_lowercase();
    assert!(text.contains("what your country can do for you"), "{text}");
    assert!(speechify_core::asr::isolate(&mut engine, &hiss)
        .unwrap()
        .samples
        .is_empty());
    let by_loudness = speechify_core::audio::trim(&quiet).speech_ms;
    assert!(
        by_loudness * 3 < found.speech_ms * 2,
        "{by_loudness} vs {} ms",
        found.speech_ms
    );
}

#[test]
fn lists_the_devices_a_model_can_run_on() {
    let listed = devices().unwrap();
    assert!(
        listed
            .iter()
            .any(|device| device.class == speechify_core::catalog::DeviceClass::Cpu),
        "{listed:?}"
    );
    assert!(listed.iter().all(|device| !device.kind.is_empty()));
}

#[test]
fn tokens_join_into_words_with_the_least_certain_piece() {
    let pieces = [
        (" Sum", 0.9),
        ("edh", 0.4),
        ("<|en|>", 0.1),
        (" ", 0.2),
        ("\u{2581}Bhat", 0.8),
        (",", 0.99),
    ];
    let words = group(pieces.iter().map(|(text, p)| (text.to_string(), *p)));
    let shown: Vec<(&str, f32)> = words.iter().map(|w| (w.word.as_str(), w.p)).collect();
    assert_eq!(shown, [("Sumedh", 0.4), ("Bhat,", 0.8)]);
    assert_eq!(group([("Hi".to_string(), 0.7)].into_iter())[0].word, "Hi");
    assert!(group([(" Hi".to_string(), f32::NAN)].into_iter()).is_empty());
    assert!(group(std::iter::empty()).is_empty());
}

#[test]
fn a_transducer_model_reports_how_sure_it_was_of_each_word() {
    let Some((_, _)) = fixture() else { return };
    let path = std::env::var_os("SPEECHIFY_TEST_TOKEN_MODEL")
        .map(PathBuf::from)
        .expect("token model fixture");
    let mut engine = Engine::open(&path, "cpu").unwrap();
    let speech = speechify_core::audio::decode_wav(include_bytes!("../fixtures/jfk.wav")).unwrap();
    let text = engine
        .transcribe(
            &speech,
            &Hint {
                language: "en",
                vocabulary: &[],
                previous: "",
            },
        )
        .unwrap();
    let heard = engine.heard();
    assert_eq!(heard.len(), text.split_whitespace().count(), "{heard:?}");
    assert!(heard.iter().all(|word| (0.0..=1.0).contains(&word.p)), "{heard:?}");
    assert!(heard.iter().any(|word| word.word.starts_with("Americans")));
}

#[test]
fn a_streaming_model_recognises_speech_as_it_comes() {
    let Some((_, model)) = fixture() else { return };
    let stop = CancelToken::new();
    let english = Hint {
        language: "en",
        ..Hint::default()
    };
    let mut whisper = Engine::open(&model, "cpu").unwrap();
    assert!(!whisper.streams());
    assert_eq!(whisper.stream_start(&english, &stop).unwrap_err(), NOT_STREAMING);

    let path = std::env::var_os("SPEECHIFY_TEST_STREAM_MODEL")
        .map(PathBuf::from)
        .expect("streaming model fixture");
    let mut engine = Engine::open(&path, "cpu").unwrap();
    assert!(engine.streams());
    // A rejected stream start must give the session back for the next recording.
    engine.languages_mut().push("bad\0language".into());
    let invalid = Hint {
        language: "bad\0language",
        ..Hint::default()
    };
    assert!(engine.stream_start(&invalid, &stop).is_err());
    assert!(engine
        .stream_feed(&[0.0; 1600], &stop)
        .unwrap_err()
        .contains("No speech"));
    let hindi = Hint {
        language: "hi",
        ..Hint::default()
    };
    assert!(engine.stream_start(&hindi, &stop).unwrap_err().contains("language"));

    let speech = speechify_core::audio::decode_wav(include_bytes!("../fixtures/jfk.wav")).unwrap();
    engine.stream_start(&english, &stop).unwrap();
    let mut seen = Streamed::default();
    for chunk in speech.chunks(8000) {
        seen = engine.stream_feed(chunk, &stop).unwrap();
    }
    assert_eq!(engine.stream_feed(&[], &stop).unwrap(), seen);
    let ended = engine.stream_end(&stop).unwrap();
    let text = ended.full.to_lowercase();
    assert!(text.contains("ask not what your country can do for you"), "{text}");
    assert!(ended.full.starts_with(seen.settled.trim()), "{ended:?} {seen:?}");

    engine.stream_start(&english, &stop).unwrap();
    engine.stream_feed(&speech[..32_000], &stop).unwrap();
    let cancelled = CancelToken::new();
    cancelled.cancel();
    let stopped = engine.stream_feed(&speech[32_000..], &cancelled).unwrap_err();
    assert_eq!(stopped, "Recognition was stopped");
    let stopped = engine.stream_start(&english, &cancelled).unwrap_err();
    assert_eq!(stopped, "Recognition was stopped");
    assert!(engine.stream_feed(&[f32::NAN; 160], &stop).is_err());
    assert!(engine.stream_end(&stop).is_err());
    engine.stream_start(&english, &stop).unwrap();
    engine.stream_feed(&speech[..32_000], &stop).unwrap();
    let again = engine.transcribe(&speech, &english).unwrap().to_lowercase();
    assert!(again.contains("ask not"), "{again}");
}

#[test]
fn explicit_unsupported_languages_fail_without_transcription() {
    let Some((_, model)) = fixture() else { return };
    let mut engine = Engine::open(&model, "cpu").unwrap();
    assert!(engine.languages_mut().contains(&"en".into()));
    assert!(engine
        .transcribe(
            &[0.0; 16000],
            &Hint {
                language: "hi",
                vocabulary: &[],
                previous: "",
            }
        )
        .unwrap_err()
        .contains("language"));
    engine.languages_mut().clear();
    assert!(engine
        .transcribe(
            &[0.0; 16000],
            &Hint {
                language: "en",
                vocabulary: &[],
                previous: "",
            }
        )
        .is_ok());
}
