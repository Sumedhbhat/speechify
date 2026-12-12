use speechify_core::Result;

pub trait AudioFiles {
    fn save_audio(&mut self, name: &str, samples: &[f32]) -> Result<()>;
    fn load_audio(&self, name: &str) -> Result<Vec<f32>>;
    fn delete_audio(&mut self, name: &str);
}
