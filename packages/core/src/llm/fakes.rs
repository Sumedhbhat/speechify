use super::Rewriter;
use crate::Result;

#[cfg(any(test, feature = "fakes"))]
pub struct Scripted {
    pub answers: std::cell::RefCell<Vec<Result<String>>>,
    pub seen: std::cell::RefCell<Vec<(String, String)>>,
}

#[cfg(any(test, feature = "fakes"))]
impl Scripted {
    pub fn new(answers: Vec<Result<String>>) -> Scripted {
        Scripted {
            answers: answers.into(),
            seen: vec![].into(),
        }
    }
}

#[cfg(any(test, feature = "fakes"))]
impl Rewriter for Scripted {
    fn rewrite(&self, system: &str, user: &str) -> Result<String> {
        self.seen.borrow_mut().push((system.into(), user.into()));
        self.answers.borrow_mut().remove(0)
    }

    fn model(&self) -> &str {
        "scripted"
    }
}

#[cfg(any(test, feature = "fakes"))]
#[derive(Clone)]
pub struct Sharing(pub std::sync::Arc<std::sync::Mutex<Scripted>>);

#[cfg(any(test, feature = "fakes"))]
impl Sharing {
    pub fn new(answers: Vec<Result<String>>) -> Sharing {
        Sharing(std::sync::Arc::new(std::sync::Mutex::new(Scripted::new(answers))))
    }

    pub fn seen(&self) -> Vec<(String, String)> {
        self.0.lock().unwrap().seen.borrow().clone()
    }
}

#[cfg(any(test, feature = "fakes"))]
impl Rewriter for Sharing {
    fn rewrite(&self, system: &str, user: &str) -> Result<String> {
        self.0.lock().unwrap().rewrite(system, user)
    }

    fn model(&self) -> &str {
        "scripted"
    }

    fn share(&self) -> Option<Box<dyn Rewriter + Send>> {
        Some(Box::new(self.clone()))
    }
}
