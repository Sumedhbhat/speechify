use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig, SupportedStreamConfig};
use speechify_core::{Recording, Result, SAMPLE_RATE};
use std::sync::mpsc::{channel, Receiver, Sender};

pub struct Microphone {
    stream: cpal::Stream,
    audio: Receiver<Vec<f32>>,
}

impl Microphone {
    pub fn open() -> Result<Microphone> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("no microphone found")?;
        let supported = preferred_config(&device)?;
        let (sender, audio) = channel();
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, sender),
            SampleFormat::I16 => build::<i16>(&device, config, sender),
            SampleFormat::I32 => build::<i32>(&device, config, sender),
            SampleFormat::U16 => build::<u16>(&device, config, sender),
            other => return Err(format!("the microphone uses an unsupported format ({other:?})").into()),
        }?;
        stream.play()?;
        Ok(Microphone { stream, audio })
    }
}

impl Recording for Microphone {
    fn take(&mut self) -> Vec<f32> {
        self.audio.try_iter().flatten().collect()
    }

    fn stop(self) -> Vec<f32> {
        drop(self.stream);
        self.audio.try_iter().flatten().collect()
    }
}

fn preferred_config(device: &cpal::Device) -> Result<SupportedStreamConfig> {
    let at_model_rate = device
        .supported_input_configs()?
        .filter_map(|range| range.try_with_sample_rate(SAMPLE_RATE))
        .min_by_key(|config| config.channels());
    Ok(match at_model_rate {
        Some(config) => config,
        None => device.default_input_config()?,
    })
}

fn build<T>(device: &cpal::Device, config: StreamConfig, sender: Sender<Vec<f32>>) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let mut resampler = Resampler::new(config.sample_rate);
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            let mono: Vec<f32> = data
                .chunks(channels)
                .map(|frame| frame.iter().map(|&sample| f32::from_sample_(sample)).sum::<f32>() / frame.len() as f32)
                .collect();
            let _ = sender.send(resampler.push(&mono));
        },
        |error| eprintln!("\nspeechify: microphone error: {error}"),
        None,
    )?;
    Ok(stream)
}

pub struct Resampler {
    step: f64,
    position: f64,
    pending: Vec<f32>,
}

impl Resampler {
    pub fn new(input_rate: u32) -> Resampler {
        Resampler {
            step: input_rate as f64 / SAMPLE_RATE as f64,
            position: 0.0,
            pending: Vec::new(),
        }
    }

    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        if self.step == 1.0 {
            return input.to_vec();
        }
        self.pending.extend_from_slice(input);
        let mut output = Vec::with_capacity((input.len() as f64 / self.step) as usize + 1);
        while self.position + 1.0 < self.pending.len() as f64 {
            let index = self.position as usize;
            let fraction = (self.position - index as f64) as f32;
            output.push(self.pending[index] * (1.0 - fraction) + self.pending[index + 1] * fraction);
            self.position += self.step;
        }
        let used = (self.position as usize).min(self.pending.len());
        self.pending.drain(..used);
        self.position -= used as f64;
        output
    }
}
