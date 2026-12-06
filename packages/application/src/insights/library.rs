use super::{compute, Insights};
use crate::library::Library;
use speechify_core::Result;

impl Library {
    pub fn insights(&self) -> Result<Insights> {
        let dictations = self.store().all()?;
        Ok(compute(&dictations, self.now()))
    }
}
