use crate::Result;

pub(super) fn explain(status: i32) -> String {
    match status {
        3 => "The speech model file is missing; download it again".into(),
        4..=6 => "The speech model file is damaged or not supported; download it again".into(),
        7 => "Not enough memory for this speech model; pick a smaller one".into(),
        8 => "The graphics driver could not run the speech model; set the device to CPU in Settings".into(),
        10 => "This speech model does not support the chosen language".into(),
        13 => "Recognition was stopped".into(),
        17 => "That recording is too long for this speech model".into(),
        other => format!("The speech engine failed (code {other})"),
    }
}

#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn check(status: i32) -> Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(explain(status))
    }
}
