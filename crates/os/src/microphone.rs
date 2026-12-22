use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig, SupportedStreamConfig};
use speechify_core::{Listener, Result, SAMPLE_RATE};
use std::time::{Duration, Instant};

const READABLE: [SampleFormat; 4] = [
    SampleFormat::F32,
    SampleFormat::I16,
    SampleFormat::I32,
    SampleFormat::U16,
];

pub struct Microphone;

impl speechify_core::Microphone for Microphone {
    type Recording = cpal::Stream;

    fn record(&self, listener: Listener) -> Result<cpal::Stream> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("no microphone found")?;
        let supported = preferred_config(&device)?;
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, listener),
            SampleFormat::I16 => build::<i16>(&device, config, listener),
            SampleFormat::I32 => build::<i32>(&device, config, listener),
            SampleFormat::U16 => build::<u16>(&device, config, listener),
            other => return Err(format!("the microphone uses an unsupported format ({other:?})").into()),
        }?;
        stream.play()?;
        Ok(stream)
    }
}

fn preferred_config(device: &cpal::Device) -> Result<SupportedStreamConfig> {
    let at_model_rate = device
        .supported_input_configs()?
        .filter_map(|range| {
            let preference = READABLE.iter().position(|format| *format == range.sample_format())?;
            let config = range.try_with_sample_rate(SAMPLE_RATE)?;
            Some(((config.channels(), preference), config))
        })
        .min_by_key(|(order, _)| *order)
        .map(|(_, config)| config);
    Ok(match at_model_rate {
        Some(config) => config,
        None => device.default_input_config()?,
    })
}

fn build<T>(device: &cpal::Device, config: StreamConfig, listener: Listener) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let mut resampler = Resampler::new(config.sample_rate);
    let failures = listener.clone();
    let stream = device.build_input_stream(
        config,
        move |data: &[T], info: &cpal::InputCallbackInfo| {
            let mono: Vec<f32> = data
                .chunks(channels)
                .map(|frame| frame.iter().map(|&sample| f32::from_sample_(sample)).sum::<f32>() / frame.len() as f32)
                .collect();
            let length = Duration::from_secs_f64(mono.len() as f64 / f64::from(config.sample_rate));
            let times = info.timestamp();
            let latency = times.callback.duration_since(times.capture).saturating_sub(length);
            let captured_until = Instant::now().checked_sub(latency).unwrap_or_else(Instant::now);
            listener.hear(resampler.push(&mono), captured_until);
        },
        move |error| failures.fail(format!("the microphone failed: {error}")),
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
            step: f64::from(input_rate) / f64::from(SAMPLE_RATE),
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
