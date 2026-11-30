use crate::audio::{self, Trimmed, RATE};
use crate::Result;
use std::ops::Range;

const MS: usize = RATE as usize / 1000;

pub trait VoiceDetector {
    fn speech(&mut self, audio: &[f32], threshold: f64) -> Result<Vec<Range<usize>>>;
}

pub fn reborrow<'b>(detector: &'b mut Option<&mut dyn VoiceDetector>) -> Option<&'b mut dyn VoiceDetector> {
    match detector {
        Some(detector) => Some(&mut **detector),
        None => None,
    }
}

pub trait SpeechService {
    fn name(&self) -> &str;
    fn begin(&mut self, streaming: bool);
    fn process(&mut self, audio: &[f32]) -> Result<Vec<f32>>;
    fn finish(&mut self) -> Result<Vec<f32>>;
}

pub type Services = [Box<dyn SpeechService + Send>];

pub fn begin(services: &mut Services, streaming: bool) {
    for service in services.iter_mut() {
        service.begin(streaming);
    }
}

pub fn process(services: &mut Services, audio: &[f32]) -> Vec<f32> {
    let mut audio = audio.to_vec();
    for service in services.iter_mut() {
        audio = service.process(&audio).unwrap_or(audio);
    }
    audio
}

pub fn finish(services: &mut Services) -> Vec<f32> {
    let mut audio = Vec::new();
    for service in services.iter_mut() {
        let mut out = if audio.is_empty() {
            Vec::new()
        } else {
            service.process(&audio).unwrap_or_else(|_| audio.clone())
        };
        out.extend(service.finish().unwrap_or_default());
        audio = out;
    }
    audio
}

pub fn clean(services: &mut Services, recording: &[f32], streaming: bool) -> Vec<f32> {
    begin(services, streaming);
    let mut out = process(services, recording);
    out.extend(finish(services));
    out
}

/// The part of a recording to recognise. Quiet recordings are first raised
/// to a normal level, so a soft voice reaches the detector and the model as
/// clearly as a loud one. A recording with no signal at all yields nothing.
pub fn isolate(detector: Option<&mut dyn VoiceDetector>, samples: &[f32]) -> Result<Trimmed> {
    let Some(loud) = audio::normalize(samples) else { return Ok(Trimmed::default()) };
    let span = audio::loudness_span(samples);
    let Some(detector) = detector else { return Ok(audio::trim(samples)) };
    let mut regions = detector.speech(&loud, audio::DETECTION.threshold)?;
    // A very soft whisper can stay under the detector's usual threshold. If
    // the recording also has sustained sound above its own background, a lower
    // threshold decides: losing someone's words is worse than a stray noise.
    if regions.is_empty() && span.is_some() {
        regions = detector.speech(&loud, audio::FALLBACK_THRESHOLD)?;
    }
    // The detector decides whether anyone spoke; the cut also keeps the span
    // loudness finds, so soft whispered words at the edges survive.
    Ok(audio::trim_to(&loud, &regions, span))
}

pub const PRE_ROLL_MS: usize = 450;
pub const HANGOVER_MS: usize = 450;
pub const STREAMING_HANGOVER_MS: usize = 1_650;
pub const DECIDE_EVERY_MS: usize = 500;
pub const CONTEXT_MS: usize = 1_000;

pub struct VoiceGate {
    detector: Box<dyn VoiceDetector + Send>,
    hangover: usize,
    window: Vec<f32>,
    context: usize,
    keep_until: usize,
}

impl VoiceGate {
    pub fn new(detector: Box<dyn VoiceDetector + Send>) -> VoiceGate {
        VoiceGate {
            detector,
            hangover: HANGOVER_MS * MS,
            window: Vec::new(),
            context: 0,
            keep_until: 0,
        }
    }

    fn decide(&mut self, end: usize) -> Vec<f32> {
        let everything = std::iter::once(0..self.window.len()).collect();
        let regions = match audio::normalize(&self.window) {
            Some(loud) => self
                .detector
                .speech(&loud, audio::FALLBACK_THRESHOLD)
                .unwrap_or(everything),
            None => Vec::new(),
        };
        let pre_roll = PRE_ROLL_MS * MS;
        let keep: Vec<Range<usize>> = std::iter::once(0..self.keep_until)
            .chain(
                regions
                    .iter()
                    .map(|region| region.start.saturating_sub(pre_roll)..region.end + self.hangover),
            )
            .chain(audio::loud_stretches(&self.window))
            .collect();
        let kept = (self.context..end)
            .filter(|index| keep.iter().any(|range| range.contains(index)))
            .map(|index| self.window[index])
            .collect();
        let reach = keep.iter().map(|range| range.end).max().unwrap_or(0);
        let from = end.saturating_sub(CONTEXT_MS * MS);
        self.window.drain(..from);
        self.context = end - from;
        self.keep_until = reach.saturating_sub(from);
        kept
    }
}

impl SpeechService for VoiceGate {
    fn name(&self) -> &str {
        "voice-gate"
    }

    fn begin(&mut self, streaming: bool) {
        self.hangover = if streaming { STREAMING_HANGOVER_MS } else { HANGOVER_MS } * MS;
        self.window.clear();
        self.context = 0;
        self.keep_until = 0;
    }

    fn process(&mut self, audio: &[f32]) -> Result<Vec<f32>> {
        self.window.extend_from_slice(audio);
        let end = self.window.len().saturating_sub(PRE_ROLL_MS * MS);
        if end < self.context + DECIDE_EVERY_MS * MS {
            return Ok(Vec::new());
        }
        Ok(self.decide(end))
    }

    fn finish(&mut self) -> Result<Vec<f32>> {
        if self.window.len() <= self.context {
            return Ok(Vec::new());
        }
        let end = self.window.len();
        Ok(self.decide(end))
    }
}

#[cfg(any(test, feature = "fakes"))]
pub struct Sounding;

#[cfg(any(test, feature = "fakes"))]
impl VoiceDetector for Sounding {
    fn speech(&mut self, audio: &[f32], _: f64) -> Result<Vec<Range<usize>>> {
        Ok(crate::testing::sounding(audio))
    }
}

#[cfg(test)]
pub(crate) struct Answering {
    pub answers: Vec<Result<Vec<Range<usize>>>>,
    pub asked: Vec<f64>,
}

#[cfg(test)]
impl Answering {
    pub fn new(answers: Vec<Result<Vec<Range<usize>>>>) -> Answering {
        Answering {
            answers,
            asked: Vec::new(),
        }
    }
}

#[cfg(test)]
impl VoiceDetector for Answering {
    fn speech(&mut self, _: &[f32], threshold: f64) -> Result<Vec<Range<usize>>> {
        self.asked.push(threshold);
        self.answers.remove(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::tone;

    fn silence(ms: usize) -> Vec<f32> {
        vec![0.0; ms * MS]
    }

    fn ms(samples: usize) -> usize {
        samples / MS
    }

    fn near(kept_ms: usize, expected_ms: usize) {
        assert!(kept_ms.abs_diff(expected_ms) <= 40, "{kept_ms} ms, not {expected_ms}");
    }

    fn gate() -> Box<dyn SpeechService + Send> {
        Box::new(VoiceGate::new(Box::new(Sounding)))
    }

    fn chunked(services: &mut Services, recording: &[f32], streaming: bool) -> Vec<f32> {
        begin(services, streaming);
        let mut out = Vec::new();
        for chunk in recording.chunks(100 * MS) {
            out.extend(process(services, chunk));
        }
        out.extend(finish(services));
        out
    }

    #[test]
    fn isolate_uses_the_detector_and_falls_back_to_loudness() {
        let speech = tone(1000, 0.01);
        let mut found = Answering::new(vec![Ok(std::iter::once(4000..8000).collect())]);
        let trimmed = isolate(Some(&mut found), &speech).unwrap();
        assert_eq!((trimmed.speech_ms, trimmed.samples.len()), (250, 12_000));
        assert_eq!(found.asked, [audio::DETECTION.threshold]);
        // What reaches the recogniser has been raised to a normal level.
        assert!(trimmed.samples.iter().any(|sample| sample.abs() > 0.2));
        // With no detector, the loudness trim of the original recording is used.
        assert_eq!(isolate(None, &speech).unwrap(), audio::trim(&speech));
        let mut broken = Answering::new(vec![Err("The voice detector failed".into())]);
        assert_eq!(
            isolate(Some(&mut broken), &speech).unwrap_err(),
            "The voice detector failed"
        );
        // No signal at all: nothing to recognise, and the detector is not asked.
        let mut untouched = Answering::new(vec![Err("must not run".into())]);
        assert_eq!(
            isolate(Some(&mut untouched), &[0.0; 16_000]).unwrap(),
            Trimmed::default()
        );
    }

    #[test]
    fn a_soft_whisper_gets_a_second_look_at_a_lower_threshold() {
        // Sustained soft sound over a quiet room: the loudness trim finds it.
        let mut soft = vec![0.0005; 8000];
        soft.extend(tone(1000, 0.02));
        soft.extend(vec![0.0005; 8000]);
        let mut second_look = Answering::new(vec![Ok(vec![]), Ok(std::iter::once(9000..20_000).collect())]);
        let kept = isolate(Some(&mut second_look), &soft).unwrap();
        assert_eq!(kept.speech_ms, 687);
        assert!(!kept.samples.is_empty());
        assert_eq!(
            second_look.asked,
            [audio::DETECTION.threshold, audio::FALLBACK_THRESHOLD]
        );
        // Nothing at the lower threshold either: nothing is kept.
        let mut nothing = Answering::new(vec![Ok(vec![]), Ok(vec![])]);
        assert!(isolate(Some(&mut nothing), &soft).unwrap().samples.is_empty());
        // Without sustained sound the lower threshold is never consulted.
        let steady = tone(1000, 0.01);
        let mut untouched = Answering::new(vec![Ok(vec![]), Err("must not run".into())]);
        assert!(isolate(Some(&mut untouched), &steady).unwrap().samples.is_empty());
    }

    #[test]
    fn the_gate_drops_what_is_not_speech_and_keeps_room_around_it() {
        let recording = [
            silence(2000),
            tone(1000, 0.3),
            silence(3000),
            tone(1000, 0.3),
            silence(2000),
        ]
        .concat();
        let mut services = vec![gate()];
        assert_eq!(services[0].name(), "voice-gate");
        let kept = chunked(&mut services, &recording, false);
        near(ms(kept.len()), 2 * (PRE_ROLL_MS + 1000 + HANGOVER_MS));
        near(ms(crate::testing::sounding(&kept).iter().map(Range::len).sum()), 2000);
        near(ms(clean(&mut services, &recording, false).len()), ms(kept.len()));
        begin(&mut services, false);
        assert!(process(&mut services, &tone(300, 0.3)).is_empty());
        assert_eq!(ms(finish(&mut services).len()), 300);
        assert!(finish(&mut services).is_empty());
    }

    #[test]
    fn a_streaming_recogniser_gets_a_longer_pause_after_speech() {
        let recording = [tone(1000, 0.3), silence(4000), tone(1000, 0.3)].concat();
        let mut services = vec![gate()];
        let kept = chunked(&mut services, &recording, true);
        near(ms(kept.len()), 1000 + STREAMING_HANGOVER_MS + PRE_ROLL_MS + 1000);
        let long = tone(5000, 0.3);
        assert!(chunked(&mut services, &long, false) == long);
    }

    #[test]
    fn silence_is_dropped_and_a_failing_detector_drops_nothing() {
        let mut services = vec![gate()];
        assert!(chunked(&mut services, &silence(3000), false).is_empty());
        let recording = [crate::testing::hiss(2000 * MS, 0.01), tone(500, 0.3)].concat();
        let failing = Answering::new((0..20).map(|_| Err("detector failed".into())).collect());
        let mut services: Vec<Box<dyn SpeechService + Send>> = vec![Box::new(VoiceGate::new(Box::new(failing)))];
        assert!(chunked(&mut services, &recording, false) == recording);
    }

    struct Halving {
        fail: bool,
        held: Vec<f32>,
    }

    impl SpeechService for Halving {
        fn name(&self) -> &str {
            "halving"
        }
        fn begin(&mut self, _: bool) {
            self.held.clear();
        }
        fn process(&mut self, audio: &[f32]) -> Result<Vec<f32>> {
            if self.fail {
                return Err("failed".into());
            }
            self.held.extend(audio.iter().map(|sample| sample / 2.0));
            let ready = self.held.len().saturating_sub(1);
            Ok(self.held.drain(..ready).collect())
        }
        fn finish(&mut self) -> Result<Vec<f32>> {
            Ok(std::mem::take(&mut self.held))
        }
    }

    #[test]
    fn services_run_in_order_and_a_failure_passes_audio_on() {
        let halving = |fail| -> Box<dyn SpeechService + Send> { Box::new(Halving { fail, held: vec![] }) };
        let mut services = vec![halving(false), halving(false)];
        assert_eq!(services[0].name(), "halving");
        begin(&mut services, false);
        assert_eq!(process(&mut services, &[4.0, 8.0, 12.0]), [1.0]);
        assert_eq!(finish(&mut services), [2.0, 3.0]);
        let mut services = vec![halving(true), halving(false)];
        assert_eq!(clean(&mut services, &[4.0, 8.0], false), [2.0, 4.0]);
        assert_eq!(clean(&mut [], &[1.0, 2.0], false), [1.0, 2.0]);
    }

    #[test]
    fn a_detector_can_be_lent_again() {
        let mut detector: Option<&mut dyn VoiceDetector> = Some(&mut Sounding);
        assert!(reborrow(&mut detector).unwrap().speech(&[0.0], 0.5).unwrap().is_empty());
        let mut none: Option<&mut dyn VoiceDetector> = None;
        assert!(reborrow(&mut none).is_none());
    }

    #[test]
    fn a_short_quiet_word_the_detector_missed_is_kept() {
        let word = tone(150, 0.02);
        let recording = [silence(1000), word, silence(1500), tone(1000, 0.3), silence(1000)].concat();
        let detector = Answering::new((0..40).map(|_| Ok(vec![])).collect());
        let mut deaf: Vec<Box<dyn SpeechService + Send>> = vec![Box::new(VoiceGate::new(Box::new(detector)))];
        let heard = chunked(&mut deaf, &recording, false);
        assert!(ms(crate::testing::sounding(&heard).iter().map(Range::len).sum()) >= 1100);
    }

    #[test]
    fn a_word_shorter_than_any_stretch_of_speech_is_kept_too() {
        let recording = [
            silence(1000),
            tone(120, 0.02),
            silence(1500),
            tone(1000, 0.3),
            silence(1000),
        ]
        .concat();
        let deaf = Answering::new((0..40).map(|_| Ok(vec![])).collect());
        let mut services: Vec<Box<dyn SpeechService + Send>> = vec![Box::new(VoiceGate::new(Box::new(deaf)))];
        let kept = chunked(&mut services, &recording, false);
        let heard = crate::testing::sounding(&kept);
        assert_eq!(heard.len(), 2, "{heard:?}");
        assert!(ms(heard[0].len()) >= 100);
    }
}
