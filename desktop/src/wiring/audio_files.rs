use super::Desktop;
use speechify_application::services::AudioFiles;
use speechify_core::audio;
use speechify_core::Result;

impl AudioFiles for Desktop {
    fn save_audio(&mut self, name: &str, samples: &[f32]) -> Result<()> {
        std::fs::create_dir_all(&self.audio_dir).map_err(|e| format!("Could not save the recording: {e}"))?;
        std::fs::write(self.audio_dir.join(name), audio::encode_wav(samples))
            .map_err(|e| format!("Could not save the recording: {e}"))
    }

    fn load_audio(&self, name: &str) -> Result<Vec<f32>> {
        let bytes =
            std::fs::read(self.audio_dir.join(name)).map_err(|e| format!("Could not read the recording: {e}"))?;
        audio::decode_wav(&bytes)
    }

    fn delete_audio(&mut self, name: &str) {
        let _ = std::fs::remove_file(self.audio_dir.join(name));
    }
}
