use crate::trace::ModelTime;
use crate::Result;

pub trait Rewriter {
    fn rewrite(&self, system: &str, user: &str) -> Result<String>;
    fn rewrite_timed(&self, system: &str, user: &str) -> Result<(String, ModelTime)> {
        self.rewrite(system, user).map(|text| (text, ModelTime::default()))
    }
    fn model(&self) -> &str;
    fn share(&self) -> Option<Box<dyn Rewriter + Send>> {
        None
    }
}
