use super::{Hint, Recognizer};
use crate::Result;
use std::sync::{Arc, Mutex};

#[cfg(any(test, feature = "fakes"))]
pub struct Fixed {
    pub answers: Vec<Result<String>>,
    pub heard: Vec<(usize, String, Vec<String>, String)>,
    pub detects: bool,
    pub gate: Option<Arc<Mutex<()>>>,
}

#[cfg(any(test, feature = "fakes"))]
impl Fixed {
    pub fn new(answers: &[&str]) -> Fixed {
        Fixed {
            answers: answers.iter().map(|text| Ok(text.to_string())).collect(),
            heard: vec![],
            detects: false,
            gate: None,
        }
    }

    pub fn detecting(answers: &[&str]) -> Fixed {
        Fixed {
            detects: true,
            ..Fixed::new(answers)
        }
    }
}

#[cfg(any(test, feature = "fakes"))]
impl Recognizer for Fixed {
    fn transcribe(&mut self, audio: &[f32], hint: &Hint) -> Result<String> {
        self.heard.push((
            audio.len(),
            hint.language.to_string(),
            hint.vocabulary.to_vec(),
            hint.previous.to_string(),
        ));
        let _open = self.gate.as_ref().map(|gate| gate.lock().unwrap());
        self.answers.remove(0)
    }

    fn name(&self) -> &str {
        "fixed"
    }

    fn detect(&mut self, audio: &[f32], _: f64) -> Option<Result<Vec<std::ops::Range<usize>>>> {
        self.detects.then(|| Ok(crate::testing::sounding(audio)))
    }
}
