use transcribe_cpp::Error;

pub(super) const LANGUAGE: &str = "This speech model does not support the chosen language";
pub(super) const STOPPED: &str = "Recognition was stopped";
pub(super) const TOO_LONG: &str = "That recording is too long for this speech model";

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn explain(error: Error) -> String {
    match error {
        Error::ModelFileNotFound(_) => "The speech model file is missing; download it again".into(),
        Error::ModelLoad(_) => "The speech model file is damaged or not supported; download it again".into(),
        Error::OutOfMemory(_) => "Not enough memory for this speech model; pick a smaller one".into(),
        Error::Backend(_) => {
            "The graphics driver could not run the speech model; set the device to CPU in Settings".into()
        }
        Error::Aborted { .. } => STOPPED.into(),
        Error::InputTooLong(_) | Error::OutputTruncated { .. } => TOO_LONG.into(),
        other => format!("The speech engine failed ({other})"),
    }
}
