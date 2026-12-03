use super::*;
use std::path::PathBuf;

/// The runtime and a tiny model, when the environment provides them
/// (`scripts/test-native.sh` and CI do). Set SPEECHIFY_REQUIRE_NATIVE=1
/// to fail instead of skipping.
fn fixture() -> Option<(PathBuf, PathBuf)> {
    let found = std::env::var_os("SPEECHIFY_NATIVE_DIR")
        .zip(std::env::var_os("SPEECHIFY_TEST_MODEL"))
        .map(|(a, b)| (PathBuf::from(a), PathBuf::from(b)));
    assert!(
        found.is_some() || std::env::var_os("SPEECHIFY_REQUIRE_NATIVE").is_none(),
        "native fixture missing"
    );
    found
}

#[test]
fn status_codes_read_like_sentences() {
    assert!(check(0).is_ok());
    for (code, word) in [
        (3, "missing"),
        (4, "damaged"),
        (7, "memory"),
        (8, "graphics driver"),
        (10, "language"),
        (17, "too long"),
        (99, "code 99"),
    ] {
        assert!(check(code).unwrap_err().contains(word), "{code}");
    }
    assert_eq!(c_string("a\0b").to_str().unwrap(), "a b");
    assert!(abi_fits(40, 40 + SPARE_BYTES) && abi_fits(48 + SPARE_BYTES, 48 + SPARE_BYTES));
    assert!(!abi_fits(200, 100) && !abi_fits(8, 16 + SPARE_BYTES));
    assert!(trusted("vulkan NVIDIA GeForce RTX 4060") && !trusted("metal Apple Paravirtual device"));
    assert_eq!(unsafe { text(ptr::null()) }, "");
    assert_eq!(unsafe { sized_text(ptr::null(), 4) }, "");
    assert_eq!(unsafe { sized_text(c"words".as_ptr(), 4) }, "word");
}

#[test]
fn transcribes_speech_on_the_cpu() {
    let Some((runtime, model)) = fixture() else { return };
    let mut engine = Engine::open(&runtime, &model, "cpu").unwrap();
    assert!(engine.device().starts_with("cpu"), "{}", engine.device());
    assert_eq!(engine.name(), model.file_stem().unwrap().to_string_lossy());
    assert!(engine.supports_vocabulary());
    let audio = crate::audio::decode_wav(include_bytes!("../fixtures/jfk.wav")).unwrap();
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
    // Whisper does not report token probabilities in this runtime.
    assert!(engine.heard().is_empty());
    // Silence must not crash, and a second run reuses the session.
    engine.transcribe(&vec![0.0; 16_000], &Hint::default()).unwrap();
    // A run nobody wants any more stops at its first decoding step,
    // and the next run is not affected.
    let stopped = AtomicBool::new(true);
    assert_eq!(
        engine.transcribe_until(&audio, &Hint::default(), &stopped).unwrap_err(),
        "Recognition was stopped"
    );
    assert!(engine
        .transcribe(&audio, &Hint::default())
        .unwrap()
        .to_lowercase()
        .contains("country"));
    // A device that cannot be trusted is swapped for the CPU.
    let fallback = Engine::open_if(&runtime, &model, "cpu", |_| false).unwrap();
    assert!(fallback.device().starts_with("cpu"));

    assert_eq!(
        Engine::open(&runtime, &model, "vulkan").err().unwrap(),
        "Restart Speechify to switch from CPU to the graphics card"
    );
    assert!(Engine::open(&runtime, &runtime.join("missing.gguf"), "cpu")
        .err()
        .unwrap()
        .contains("missing"));
    let junk = crate::testing::temp_dir("native").join("junk.gguf");
    std::fs::write(&junk, b"not a model").unwrap();
    assert!(Engine::open(&runtime, &junk, "cpu").is_err());
}

#[test]
fn the_voice_detector_keeps_quiet_speech_and_ignores_hiss() {
    let Some((runtime, model)) = fixture() else { return };
    let mut detector = Detector::open(&runtime, &runtime.join(DETECTOR_FILE), "cpu").unwrap();
    let speech = crate::audio::decode_wav(include_bytes!("../fixtures/jfk.wav")).unwrap();
    let how = crate::audio::DETECTION;
    let regions = detector.speech(&speech, &how).unwrap();
    assert!(!regions.is_empty() && regions.iter().all(|r| r.start < r.end && r.end <= speech.len()));
    assert!(detector.speech(&vec![0.0; 32_000], &how).unwrap().is_empty());
    assert!(detector.speech(&[], &how).unwrap().is_empty());
    assert!(detector.speech(&[f32::NAN; 600], &how).is_err());
    // A speech model is not a detector, and a missing file is reported.
    let not_a_detector = Detector::open(&runtime, &model, "cpu").err().unwrap();
    assert_eq!(not_a_detector, "That file is not a voice-detection model");
    assert!(Detector::open(&runtime, &runtime.join("missing.gguf"), "cpu").is_err());

    // End to end: 50 dB quieter than recorded, under microphone hiss,
    // the speech is still found and understood; the hiss alone is not speech.
    let engine = Engine::open(&runtime, &model, "cpu").unwrap();
    let mut plain = Engine::open(&runtime, &model, "cpu").unwrap();
    assert!(plain.detect(&speech, 0.35).is_none());
    let mut engine = engine.with_detector(detector);
    let hiss = crate::testing::hiss(speech.len(), 0.0005);
    let quiet: Vec<f32> = speech.iter().zip(&hiss).map(|(s, n)| s * 0.003 + n).collect();
    let found = crate::asr::isolate(&mut engine, &quiet).unwrap();
    assert!(found.speech_ms > 6000, "only {} ms of speech found", found.speech_ms);
    let hint = Hint {
        language: "en",
        vocabulary: &[],
        previous: "",
    };
    let text = engine.transcribe(&found.samples, &hint).unwrap().to_lowercase();
    assert!(text.contains("what your country can do for you"), "{text}");
    assert!(crate::asr::isolate(&mut engine, &hiss).unwrap().samples.is_empty());
    // The loudness trim alone hears much less of it.
    let by_loudness = crate::audio::trim(&quiet).speech_ms;
    assert!(
        by_loudness * 3 < found.speech_ms * 2,
        "{by_loudness} vs {} ms",
        found.speech_ms
    );
}

#[test]
fn lists_the_devices_a_model_can_run_on() {
    let Some((runtime, _)) = fixture() else { return };
    let listed = devices(&runtime).unwrap();
    // Every machine has its CPU; tests register only the CPU backend.
    assert!(
        listed
            .iter()
            .any(|device| device.class == crate::catalog::DeviceClass::Cpu),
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
    // A first token without a leading space still starts a word.
    assert_eq!(group([("Hi".to_string(), 0.7)].into_iter())[0].word, "Hi");
    assert!(group([(" Hi".to_string(), f32::NAN)].into_iter()).is_empty());
    assert!(group(std::iter::empty()).is_empty());
}

#[test]
fn a_transducer_model_reports_how_sure_it_was_of_each_word() {
    let Some((runtime, _)) = fixture() else { return };
    let path = std::env::var_os("SPEECHIFY_TEST_TOKEN_MODEL")
        .map(PathBuf::from)
        .expect("token model fixture");
    let mut engine = Engine::open(&runtime, &path, "cpu").unwrap();
    let speech = crate::audio::decode_wav(include_bytes!("../fixtures/jfk.wav")).unwrap();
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
    let Some((runtime, model)) = fixture() else { return };
    let stop = AtomicBool::new(false);
    let english = Hint {
        language: "en",
        ..Hint::default()
    };
    // An ordinary model cannot stream.
    let mut whisper = Engine::open(&runtime, &model, "cpu").unwrap();
    assert!(!whisper.streams());
    assert_eq!(whisper.stream_start(&english, &stop).unwrap_err(), NOT_STREAMING);

    let path = std::env::var_os("SPEECHIFY_TEST_STREAM_MODEL")
        .map(PathBuf::from)
        .expect("streaming model fixture");
    let mut engine = Engine::open(&runtime, &path, "cpu").unwrap();
    assert!(engine.streams());
    assert!(engine
        .stream_feed(&[0.0; 1600], &stop)
        .unwrap_err()
        .contains("No speech"));
    let hindi = Hint {
        language: "hi",
        ..Hint::default()
    };
    assert!(engine.stream_start(&hindi, &stop).unwrap_err().contains("language"));

    let speech = crate::audio::decode_wav(include_bytes!("../fixtures/jfk.wav")).unwrap();
    engine.stream_start(&english, &stop).unwrap();
    let mut seen = Streamed::default();
    for chunk in speech.chunks(8000) {
        seen = engine.stream_feed(chunk, &stop).unwrap();
    }
    // Nothing new leaves the text as it was.
    assert_eq!(engine.stream_feed(&[], &stop).unwrap(), seen);
    let ended = engine.stream_end(&stop).unwrap();
    let text = ended.full.to_lowercase();
    assert!(text.contains("ask not what your country can do for you"), "{text}");
    assert!(ended.full.starts_with(seen.settled.trim()), "{ended:?} {seen:?}");

    // A stream given up halfway, as a cancel does, is told to stop...
    engine.stream_start(&english, &stop).unwrap();
    engine.stream_feed(&speech[..32_000], &stop).unwrap();
    let cancelled = AtomicBool::new(true);
    let stopped = engine.stream_feed(&speech[32_000..], &cancelled).unwrap_err();
    assert_eq!(stopped, "Recognition was stopped");
    // A start that was cancelled leaves the stream alone.
    let stopped = engine.stream_start(&english, &cancelled).unwrap_err();
    assert_eq!(stopped, "Recognition was stopped");
    // A step that fails ends the stream.
    assert!(engine.stream_feed(&[f32::NAN; 160], &stop).is_err());
    assert!(engine.stream_end(&stop).is_err());
    // ...and one simply left behind does not get in the way of the next run.
    engine.stream_start(&english, &stop).unwrap();
    engine.stream_feed(&speech[..32_000], &stop).unwrap();
    let again = engine.transcribe(&speech, &english).unwrap().to_lowercase();
    assert!(again.contains("ask not"), "{again}");
}

#[test]
fn a_missing_runtime_is_reported() {
    let dir = crate::testing::temp_dir("no-runtime");
    let error = unsafe { load_runtime(&dir, MASK_CPU) }.err().unwrap();
    assert!(error.starts_with("The speech runtime is not installed"), "{error}");
    std::fs::write(dir.join(LIBRARY), b"junk").unwrap();
    let error = unsafe { load_runtime(&dir, MASK_CPU) }.err().unwrap();
    assert!(error.starts_with("The speech runtime could not be opened"), "{error}");
}

#[test]
fn runtime_loading_recovers_before_backend_initialization() {
    let Some((dir, _)) = fixture() else { return };
    let missing = crate::testing::temp_dir("runtime-retry");
    let cache = OnceLock::new();
    assert!(runtime(&cache, &missing, MASK_CPU)
        .err()
        .unwrap()
        .contains("not installed"));
    assert_eq!(runtime(&cache, &dir, MASK_CPU).unwrap().mask, MASK_CPU);
    assert!(runtime(&cache, &missing, MASK_CPU).is_ok());
    let failed = OnceLock::new();
    failed.set(Err("backend initialization failed".into())).ok().unwrap();
    assert_eq!(
        runtime(&failed, &dir, MASK_CPU).err().unwrap(),
        "backend initialization failed"
    );
}

#[test]
fn explicit_unsupported_languages_fail_without_transcription() {
    let Some((runtime, model)) = fixture() else { return };
    let mut engine = Engine::open(&runtime, &model, "cpu").unwrap();
    assert!(engine.languages.contains(&"en".into()));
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
    engine.languages.clear();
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
