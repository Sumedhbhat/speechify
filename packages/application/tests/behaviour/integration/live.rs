use crate::fakes::{notice, paused_speech, rig, Rig};
use speechify_application::shortcuts::Bind;
use speechify_core::asr::{Fixed, Shared};
use speechify_core::llm::Sharing;
use speechify_core::trace::Stage;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LONG: &str = "so the plan for the launch is simple we finish the review on monday we fix whatever it finds on tuesday and wednesday and we ship on thursday morning if nothing else comes up before then and the build stays green.";

fn tick_until(rig: &mut Rig, done: &dyn Fn(&Rig) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(rig) {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(1));
        rig.tick();
    }
}

#[test]
fn pieces_recognised_while_speaking_join_into_one_pasted_dictation() {
    let mut rig = rig(&["first part", "and the second part"]);
    rig.app.engines.asr.detects = true;
    rig.desk().audio = paused_speech();
    rig.press(Bind::PushToTalk);
    for _ in 0..5 {
        rig.wait(1000);
        rig.tick();
    }
    assert_eq!(rig.app.engines.asr.heard.len(), 1);
    rig.wait(2000);
    rig.release(Bind::PushToTalk);
    assert_eq!(rig.pasted(), ["First part and the second part. "]);
    assert_eq!(rig.desk().saved[0].1, paused_speech().len());
}

#[test]
fn a_release_or_a_cancel_never_waits_for_work_in_the_background() {
    let mut rig = rig(&[]);
    rig.set(|settings| settings.rewrite.enabled = true);
    let gate = Arc::new(Mutex::new(()));
    let mut fixed = Fixed::detecting(&[LONG, LONG, "and that is all for this week"]);
    fixed.gate = Some(gate.clone());
    rig.app.engines.shared = Some(Shared::new(fixed));
    let llm = Sharing::new(vec![
        Ok("The plan is simple.".into()),
        Ok("That is all for this week.".into()),
    ]);
    rig.app.engines.sharing = Some(llm.clone());
    rig.desk().audio = paused_speech();

    let held = gate.lock().unwrap();
    rig.press(Bind::PushToTalk);
    rig.wait(5000);
    rig.tick();
    rig.tap(Bind::Cancel);
    assert_eq!(rig.last_bar(), notice("Dictation cancelled", false, true));
    drop(held);

    rig.press(Bind::PushToTalk);
    rig.wait(5000);
    let model = llm.0.clone();
    let (ready, started) = std::sync::mpsc::channel();
    let (go, waiting) = std::sync::mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let _thinking = model.lock().unwrap();
        ready.send(()).unwrap();
        waiting.recv().unwrap();
        std::thread::sleep(Duration::from_millis(100));
    });
    started.recv().unwrap();
    tick_until(&mut rig, &|_| Arc::strong_count(&llm.0) > 3);
    go.send(()).unwrap();
    rig.wait(2000);
    rig.release(Bind::PushToTalk);
    holder.join().unwrap();
    assert_eq!(rig.pasted(), ["The plan is simple. That is all for this week. "]);
    assert_eq!(llm.seen().len(), 2);
    let trace = rig.last().trace;
    let settle = trace.iter().find(|span| span.stage == Stage::Settle).unwrap();
    assert!(settle.at_ms >= 0);
    assert_eq!(trace.iter().filter(|span| span.stage == Stage::Model).count(), 2);
}
