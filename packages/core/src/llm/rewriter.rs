use crate::trace::ModelTime;
use crate::Result;

pub trait Rewriter {
    fn rewrite(&self, system: &str, user: &str) -> Result<String>;
    fn rewrite_timed(&self, system: &str, user: &str) -> Result<(String, ModelTime)> {
        self.rewrite(system, user).map(|text| (text, ModelTime::default()))
    }
    fn model(&self) -> &str;
    /// Another handle on this model, for a thread of its own, if it can be
    /// used from one. `None` means it works only where it is.
    fn share(&self) -> Option<Box<dyn Rewriter + Send>> {
        None
    }
}
