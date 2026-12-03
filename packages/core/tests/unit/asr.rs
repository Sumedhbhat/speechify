use super::*;
use crate::testing::{Reply, Server};

/// A model made to stream: each feed settles the next text in `settles`
/// (the last one stays once they run out), and ending gives `ending`.
pub(crate) struct Talker {
    pub settles: Vec<Result<String>>,
    pub ending: Result<String>,
    /// What recognising the whole recording at once gives.
    pub whole: String,
    pub detects: bool,
    pub started: usize,
    pub fed: usize,
    /// Each feed waits until this is free.
    pub gate: Option<Arc<Mutex<()>>>,
}

impl Talker {
    pub fn new(settles: &[&str], ending: &str) -> Talker {
        Talker {
            settles: settles.iter().map(|text| Ok(text.to_string())).collect(),
            ending: Ok(ending.into()),
            whole: String::new(),
            detects: true,
            started: 0,
            fed: 0,
            gate: None,
        }
    }
}

impl Recognizer for Talker {
    fn transcribe(&mut self, _: &[f32], _: &Hint) -> Result<String> {
        Ok(self.whole.clone())
    }
    fn name(&self) -> &str {
        "talker"
    }
    fn detect(&mut self, audio: &[f32], _: f64) -> Option<Result<Vec<std::ops::Range<usize>>>> {
        self.detects.then(|| Ok(crate::testing::sounding(audio)))
    }
    fn streams(&self) -> bool {
        true
    }
    fn stream_start(&mut self, hint: &Hint, _: &AtomicBool) -> Result<()> {
        assert_eq!(hint.language, "en");
        self.started += 1;
        Ok(())
    }
    fn stream_feed(&mut self, audio: &[f32], _: &AtomicBool) -> Result<Streamed> {
        let _open = self.gate.as_ref().map(|gate| gate.lock().unwrap());
        self.fed += audio.len();
        let next = if self.settles.len() > 1 { self.settles.remove(0) } else { self.settles[0].clone() };
        next.map(|settled| Streamed {
            full: settled.clone(),
            settled,
        })
    }
    fn stream_end(&mut self, _: &AtomicBool) -> Result<Streamed> {
        self.ending.clone().map(|full| Streamed {
            settled: full.clone(),
            full,
        })
    }
}

#[test]
fn an_ordinary_recogniser_cannot_stream() {
    let mut fixed = Fixed::new(&[]);
    let stop = AtomicBool::new(false);
    assert!(!fixed.streams() && !Shared::new(Fixed::new(&[])).streams());
    assert_eq!(
        fixed
            .stream_start(&Hint::default(), &AtomicBool::new(false))
            .unwrap_err(),
        NOT_STREAMING
    );
    assert_eq!(fixed.stream_feed(&[0.0], &stop).unwrap_err(), NOT_STREAMING);
    assert_eq!(fixed.stream_end(&stop).unwrap_err(), NOT_STREAMING);
}

#[test]
fn a_shared_recogniser_can_wait_for_its_other_handles() {
    let mut shared = Shared::new(Fixed::new(&[]));
    assert!(shared.wait_alone(Duration::ZERO));
    let other = shared.share().unwrap();
    assert!(!shared.wait_alone(Duration::from_millis(10)));
    let gone = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        drop(other);
    });
    assert!(shared.wait_alone(Duration::from_secs(5)));
    gone.join().unwrap();
    // A speech server can be asked from anywhere.
    let mut remote = Remote::new("http://127.0.0.1:9", "", "model");
    assert_eq!(remote.share().unwrap().name(), "model");
}

/// A recogniser whose detector gives these answers in turn, then none.
struct Detecting(Vec<Option<Result<Vec<std::ops::Range<usize>>>>>);

impl Recognizer for Detecting {
    fn transcribe(&mut self, audio: &[f32], _: &Hint) -> Result<String> {
        Ok(audio.len().to_string())
    }
    fn name(&self) -> &str {
        "detecting"
    }
    fn detect(&mut self, _: &[f32], _: f64) -> Option<Result<Vec<std::ops::Range<usize>>>> {
        if self.0.is_empty() {
            None
        } else {
            self.0.remove(0)
        }
    }
}

#[test]
fn isolate_uses_the_detector_and_falls_back_to_loudness() {
    let speech = crate::audio::tone(1000, 0.01);
    let mut found = Detecting(vec![Some(Ok(std::iter::once(4000..8000).collect()))]);
    let trimmed = isolate(&mut found, &speech).unwrap();
    assert_eq!((trimmed.speech_ms, trimmed.samples.len()), (250, 12_000));
    // What reaches the recogniser has been raised to a normal level.
    assert!(trimmed.samples.iter().any(|sample| sample.abs() > 0.2));
    assert_eq!(found.transcribe(&trimmed.samples, &Hint::default()).unwrap(), "12000");
    assert_eq!(found.name(), "detecting");
    // With no detector, the loudness trim of the original recording is used.
    assert_eq!(isolate(&mut found, &speech).unwrap(), crate::audio::trim(&speech));
    let mut broken = Detecting(vec![Some(Err("The voice detector failed".into()))]);
    assert_eq!(isolate(&mut broken, &speech).unwrap_err(), "The voice detector failed");
    // No signal at all: nothing to recognise, and the detector is not asked.
    let mut untouched = Detecting(vec![Some(Err("must not run".into()))]);
    assert_eq!(
        isolate(&mut untouched, &[0.0; 16_000]).unwrap(),
        crate::audio::Trimmed::default()
    );
}

#[test]
fn a_soft_whisper_gets_a_second_look_at_a_lower_threshold() {
    // Sustained soft sound over a quiet room: the loudness trim finds it.
    let mut soft = vec![0.0005; 8000];
    soft.extend(crate::audio::tone(1000, 0.02));
    soft.extend(vec![0.0005; 8000]);
    let mut second_look = Detecting(vec![
        Some(Ok(vec![])),
        Some(Ok(std::iter::once(9000..20_000).collect())),
    ]);
    let kept = isolate(&mut second_look, &soft).unwrap();
    assert_eq!(kept.speech_ms, 687);
    assert!(!kept.samples.is_empty());
    // Nothing at the lower threshold either: nothing is kept.
    let mut nothing = Detecting(vec![Some(Ok(vec![])), Some(Ok(vec![]))]);
    assert!(isolate(&mut nothing, &soft).unwrap().samples.is_empty());
    let mut gone = Detecting(vec![Some(Ok(vec![]))]);
    assert!(isolate(&mut gone, &soft).unwrap().samples.is_empty());
    // Without sustained sound the lower threshold is never consulted.
    let steady = crate::audio::tone(1000, 0.01);
    let mut untouched = Detecting(vec![Some(Ok(vec![])), Some(Err("must not run".into()))]);
    assert!(isolate(&mut untouched, &steady).unwrap().samples.is_empty());
}

#[test]
fn prompt_sets_style_and_newest_terms() {
    assert_eq!(
        prompt(&Hint {
            language: "en",
            vocabulary: &[],
            previous: "",
        }),
        STYLE_PROMPT
    );
    assert_eq!(
        prompt(&Hint {
            language: "hi",
            vocabulary: &[],
            previous: "",
        }),
        ""
    );
    let terms = vec!["Sumedh".to_string(), "kubectl".to_string()];
    assert_eq!(
        prompt(&Hint {
            language: "",
            vocabulary: &terms,
            previous: "",
        }),
        format!("{STYLE_PROMPT} Glossary: Sumedh, kubectl.")
    );
    assert_eq!(
        prompt(&Hint {
            language: "hi",
            vocabulary: &terms,
            previous: "",
        }),
        "Glossary: Sumedh, kubectl."
    );
    let many: Vec<String> = (0..100).map(|i| format!("Term{i:03}")).collect();
    let long = prompt(&Hint {
        language: "hi",
        vocabulary: &many,
        previous: "",
    });
    assert!(long.ends_with("Term098, Term099.") && !long.contains("Term000") && long.len() < 430);
    // A later piece also gets the end of what was said before it.
    let before = prompt(&Hint {
        language: "en",
        vocabulary: &[],
        previous: " We met on Monday. ",
    });
    assert_eq!(before, format!("{STYLE_PROMPT} We met on Monday."));
    let story = (0..100).map(|i| format!("w{i:02}")).collect::<Vec<_>>().join(" ");
    let tail = prompt(&Hint {
        language: "hi",
        vocabulary: &[],
        previous: &story,
    });
    // Whole words only, the newest ones, at most 200 characters.
    assert!(
        tail.ends_with("w98 w99") && tail.starts_with('w') && tail.len() <= 200,
        "{tail}"
    );
    assert!(!tail.contains("w49"));
    // A wide space is still a word boundary, and is cut after whole.
    let wide = format!("{}\u{3000}{}", "x".repeat(150), "y".repeat(100));
    assert_eq!(
        prompt(&Hint {
            language: "hi",
            vocabulary: &[],
            previous: &wide,
        }),
        "y".repeat(100)
    );
    let unbroken = "x".repeat(300);
    assert_eq!(
        prompt(&Hint {
            language: "hi",
            vocabulary: &[],
            previous: &unbroken,
        }),
        ""
    );
}

#[test]
fn phantom_phrases_need_too_little_speech() {
    assert!(is_phantom("Thank you.", 300));
    assert!(is_phantom(" Thanks for watching! ", 500));
    assert!(!is_phantom("Thank you.", 900));
    assert!(!is_phantom("Thank you for the update.", 200));
    assert!(is_phantom("you", 100));
}

#[test]
fn sound_tags_are_removed() {
    assert_eq!(strip_tags("[BLANK_AUDIO]"), "");
    assert_eq!(strip_tags("Hello (music) there [noise] friend"), "Hello there friend");
    assert_eq!(strip_tags("a ) b"), "a ) b");
}

#[test]
fn remote_uploads_a_wav_with_the_prompt() {
    let server = Server::start(vec![
        Reply::json(r#"{"text":" Hello there. "}"#),
        Reply::json("{}"),
        Reply::status(503, "loading"),
    ]);
    let mut remote = Remote::new(&format!("{}/v1/", server.base()), "key", "whisper-large-v3-turbo");
    let terms = vec!["Sumedh".to_string()];
    assert_eq!(
        remote
            .transcribe(
                &[0.0; 160],
                &Hint {
                    language: "en",
                    vocabulary: &terms,
                    previous: "",
                }
            )
            .unwrap(),
        "Hello there."
    );
    assert_eq!(remote.name(), "whisper-large-v3-turbo");
    assert!(remote.detect(&[0.0], 0.35).is_none());
    {
        let requests = server.requests();
        let body = String::from_utf8_lossy(&requests[0].body).to_string();
        assert!(requests[0].head.starts_with("POST /v1/audio/transcriptions "));
        assert!(requests[0].head.contains("multipart/form-data; boundary=speechify-"));
        assert!(body.contains("name=\"model\"\r\n\r\nwhisper-large-v3-turbo\r\n"));
        assert!(body.contains("name=\"language\"\r\n\r\nen\r\n"));
        assert!(body.contains("Glossary: Sumedh."));
        assert!(body.contains("filename=\"audio.wav\"") && body.contains("RIFF"));
    }
    assert_eq!(
        remote.transcribe(&[0.0; 160], &Hint::default()).unwrap_err(),
        "The speech server sent no text"
    );
    assert!(!String::from_utf8_lossy(&server.requests()[1].body).contains("name=\"language\""));
    assert!(remote
        .transcribe(&[0.0; 160], &Hint::default())
        .unwrap_err()
        .contains("503"));
}

#[test]
fn fixed_recogniser_replays_and_records() {
    let mut fixed = Fixed::new(&["one"]);
    assert_eq!(
        fixed
            .transcribe(
                &[0.0; 3],
                &Hint {
                    language: "en",
                    vocabulary: &[],
                    previous: "",
                }
            )
            .unwrap(),
        "one"
    );
    assert_eq!(fixed.heard, vec![(3, "en".to_string(), vec![], String::new())]);
    assert_eq!(fixed.name(), "fixed");
}

#[test]
fn sound_tags_preserve_parentheses_brackets_and_unclosed_content() {
    assert_eq!(
        strip_tags("Meet me (tomorrow) [at noon]. (MUSIC)"),
        "Meet me (tomorrow) [at noon]."
    );
    assert_eq!(strip_tags("Keep (an unfinished thought"), "Keep (an unfinished thought");
    assert_eq!(
        strip_tags("Use array[index] and (nested (notes))"),
        "Use array[index] and (nested (notes))"
    );
}

#[test]
fn remote_transcription_timeout_can_be_set_for_the_server() {
    let server = Server::start(vec![Reply::json(r#"{"text":"hello"}"#).delayed(250)]);
    let mut remote = Remote::with_timeout(&server.base(), "", "asr", Duration::from_millis(50));
    assert!(remote
        .transcribe(&[0.0; 160], &Hint::default())
        .unwrap_err()
        .contains("took too long"));
    let server = Server::start(vec![Reply::json(r#"{"text":"hello"}"#).delayed(250)]);
    let mut remote = Remote::with_timeout(&server.base(), "", "asr", Duration::from_secs(5));
    assert_eq!(remote.transcribe(&[0.0; 160], &Hint::default()).unwrap(), "hello");
}
