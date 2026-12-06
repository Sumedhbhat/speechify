use cpal::traits::{DeviceTrait, HostTrait};
use cpal::{FromSample, SampleFormat, SizedSample, SupportedStreamConfig};

pub(super) fn inputs() -> Vec<cpal::Device> {
    cpal::default_host()
        .input_devices()
        .map(Iterator::collect)
        .unwrap_or_default()
}

pub(super) fn default_input() -> Option<cpal::Device> {
    cpal::default_host().default_input_device()
}

pub(super) fn default_output() -> Option<cpal::Device> {
    cpal::default_host().default_output_device()
}

fn build_input<T>(
    device: &cpal::Device,
    supported: &SupportedStreamConfig,
    mut deliver: impl FnMut(&[f32]) + Send + 'static,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let config = supported.config();
    let channels = config.channels.max(1) as usize;
    let mut mono = Vec::new();
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            super::to_mono(data, channels, &mut mono);
            deliver(&mono);
        },
        |_| {},
        None,
    )
}

pub(super) fn input(
    device: &cpal::Device,
    supported: &SupportedStreamConfig,
    deliver: impl FnMut(&[f32]) + Send + 'static,
) -> Result<cpal::Stream, String> {
    match supported.sample_format() {
        SampleFormat::I8 => build_input::<i8>(device, supported, deliver),
        SampleFormat::U8 => build_input::<u8>(device, supported, deliver),
        SampleFormat::I24 => build_input::<cpal::I24>(device, supported, deliver),
        SampleFormat::U24 => build_input::<cpal::U24>(device, supported, deliver),
        SampleFormat::U32 => build_input::<u32>(device, supported, deliver),
        SampleFormat::I64 => build_input::<i64>(device, supported, deliver),
        SampleFormat::U64 => build_input::<u64>(device, supported, deliver),
        SampleFormat::F64 => build_input::<f64>(device, supported, deliver),
        SampleFormat::F32 => build_input::<f32>(device, supported, deliver),
        SampleFormat::I16 => build_input::<i16>(device, supported, deliver),
        SampleFormat::U16 => build_input::<u16>(device, supported, deliver),
        SampleFormat::I32 => build_input::<i32>(device, supported, deliver),
        other => return Err(format!("The microphone uses an unsupported format ({other:?}).")),
    }
    .map_err(|e| format!("The microphone could not be opened: {e}. Check that Speechify is allowed to use it."))
}

fn build_output<T>(
    device: &cpal::Device,
    supported: &SupportedStreamConfig,
    sound: Vec<f32>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let config = supported.config();
    let channels = config.channels.max(1) as usize;
    let mut position = 0;
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            for frame in data.chunks_mut(channels) {
                let value = sound.get(position).copied().unwrap_or(0.0);
                position += 1;
                frame.fill(T::from_sample_(value));
            }
        },
        |_| {},
        None,
    )
}

pub(super) fn output(
    device: &cpal::Device,
    supported: &SupportedStreamConfig,
    sound: Vec<f32>,
) -> Option<cpal::Stream> {
    match supported.sample_format() {
        SampleFormat::I8 => build_output::<i8>(device, supported, sound),
        SampleFormat::U8 => build_output::<u8>(device, supported, sound),
        SampleFormat::I24 => build_output::<cpal::I24>(device, supported, sound),
        SampleFormat::U24 => build_output::<cpal::U24>(device, supported, sound),
        SampleFormat::I32 => build_output::<i32>(device, supported, sound),
        SampleFormat::U32 => build_output::<u32>(device, supported, sound),
        SampleFormat::I64 => build_output::<i64>(device, supported, sound),
        SampleFormat::U64 => build_output::<u64>(device, supported, sound),
        SampleFormat::F64 => build_output::<f64>(device, supported, sound),
        SampleFormat::F32 => build_output::<f32>(device, supported, sound),
        SampleFormat::I16 => build_output::<i16>(device, supported, sound),
        SampleFormat::U16 => build_output::<u16>(device, supported, sound),
        _ => return None,
    }
    .ok()
}
