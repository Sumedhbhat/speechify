use speechify_application::services::Engines;
use speechify_application::Result;
use speechify_core::asr::{Fixed, Recognizer, Shared};
use speechify_core::llm::{Rewriter, Scripted, Sharing};
use speechify_core::settings::Settings;

pub struct Models {
    pub asr: Fixed,
    pub llm: Option<Scripted>,
    pub shared: Option<Shared<Fixed>>,
    pub sharing: Option<Sharing>,
    pub teacher_asr: Fixed,
    pub broken: Option<String>,
    pub warmed: Vec<Settings>,
    pub asked: Vec<Settings>,
}

impl Models {
    pub fn hearing(heard: &[&str]) -> Models {
        Models {
            asr: Fixed::new(heard),
            llm: None,
            shared: None,
            sharing: None,
            teacher_asr: Fixed::new(&[]),
            broken: None,
            warmed: Vec::new(),
            asked: Vec::new(),
        }
    }

    pub fn llm_seen(&self) -> usize {
        self.llm.as_ref().map_or(0, |llm| llm.seen.borrow().len())
    }
}

impl Engines for Models {
    fn everyday(&mut self, settings: &Settings) -> Result<(&mut dyn Recognizer, Option<&dyn Rewriter>)> {
        self.asked.push(settings.clone());
        if let Some(error) = &self.broken {
            return Err(error.clone());
        }
        let llm = match &self.sharing {
            Some(sharing) => Some(sharing as &dyn Rewriter),
            None => self.llm.as_ref().map(|llm| llm as &dyn Rewriter),
        };
        match &mut self.shared {
            Some(shared) => Ok((shared, llm)),
            None => Ok((&mut self.asr, llm)),
        }
    }
    fn teacher(&mut self, _: &Settings) -> Result<(&mut dyn Recognizer, Option<&dyn Rewriter>)> {
        if let Some(error) = &self.broken {
            return Err(error.clone());
        }
        Ok((&mut self.teacher_asr, None))
    }
    fn warm(&mut self, settings: &Settings) {
        self.warmed.push(settings.clone());
    }
}
