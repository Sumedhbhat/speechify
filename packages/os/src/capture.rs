use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

mod device;

pub type OnChunk = Box<dyn FnMut(&[f32]) + Send>;

fn name(device: &cpal::Device) -> String {
    device
        .description()
        .map(|description| description.name().to_string())
        .unwrap_or_default()
}

pub fn microphones() -> Vec<String> {
    device::inputs()
        .iter()
        .map(name)
        .filter(|name| !name.is_empty())
        .collect()
}

pub struct Recorder {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    // CPAL backends have thread-affine lifetime requirements.
    _thread: PhantomData<Rc<()>>,
}

fn to_mono<T: SizedSample>(data: &[T], channels: usize, mono: &mut Vec<f32>)
where
    f32: FromSample<T>,
{
    mono.clear();
    mono.extend(
        data.chunks_exact(channels.max(1))
            .map(|frame| frame.iter().map(|sample| f32::from_sample_(*sample)).sum::<f32>() / frame.len() as f32),
    );
}

impl Recorder {
    /// Opens the named microphone, or the system default when `microphone`
    /// is empty or no longer plugged in.
    pub fn start(microphone: &str, mut on_chunk: OnChunk) -> Result<Recorder, String> {
        let named = device::inputs()
            .into_iter()
            .find(|device| !microphone.is_empty() && name(device) == microphone);
        let device = named
            .or_else(device::default_input)
            .ok_or("No microphone found. Plug one in or check your sound settings.")?;
        let supported = device
            .default_input_config()
            .map_err(|e| format!("The microphone could not be opened: {e}"))?;
        let rate = supported.config().sample_rate;
        let samples = Arc::new(Mutex::new(Vec::with_capacity(rate as usize * 30)));
        let recorded = samples.clone();
        let stream = device::input(&device, &supported, move |mono| {
            on_chunk(mono);
            if let Ok(mut all) = recorded.lock() {
                all.extend_from_slice(mono);
            }
        })?;
        stream
            .play()
            .map_err(|e| format!("The microphone could not be started: {e}"))?;
        Ok(Recorder {
            stream,
            samples,
            rate,
            _thread: PhantomData,
        })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn take(&self) -> Vec<f32> {
        self.samples
            .lock()
            .map(|mut all| std::mem::take(&mut *all))
            .unwrap_or_default()
    }

    pub fn stop(self) -> (Vec<f32>, u32) {
        drop(self.stream);
        let samples = self
            .samples
            .lock()
            .map(|mut all| std::mem::take(&mut *all))
            .unwrap_or_default();
        (samples, self.rate)
    }
}

/// Plays a short sound on the default output without blocking. `make`
/// synthesises it for the device's sample rate. Failures are silent: a
/// missing speaker must never get in the way of dictation.
pub fn play(make: impl FnOnce(u32) -> Vec<f32> + Send + 'static) {
    std::thread::spawn(move || {
        let Some((device, supported)) = device::default_output()
            .and_then(|device| device.default_output_config().ok().map(|supported| (device, supported)))
        else {
            return;
        };
        let rate = supported.config().sample_rate;
        let sound = make(rate);
        let length = std::time::Duration::from_millis(sound.len() as u64 * 1000 / rate.max(1) as u64 + 120);
        if let Some(_stream) = device::output(&device, &supported, sound).filter(|stream| stream.play().is_ok()) {
            std::thread::sleep(length);
        }
    });
}
