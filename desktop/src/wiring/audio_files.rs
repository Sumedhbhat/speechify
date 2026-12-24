use super::Desktop;
use speechify_application::services::AudioFiles;
use speechify_application::storage::Recordings;
use speechify_core::Result;

impl AudioFiles for Desktop {
    fn save_audio(&mut self, name: &str, samples: &[f32]) -> Result<()> {
        Recordings::new(self.audio_dir.clone()).save(name, samples)
    }

    fn load_audio(&self, name: &str) -> Result<Vec<f32>> {
        Recordings::new(self.audio_dir.clone()).load(name)
    }

    fn delete_audio(&mut self, name: &str) {
        Recordings::new(self.audio_dir.clone()).delete(name);
    }
}
