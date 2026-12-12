use speechify_core::job::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[test]
fn a_job_answers_when_done_and_is_told_to_stop_when_dropped() {
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().unwrap();
    let inside = gate.clone();
    let job = Job::start(move |_| {
        let _open = inside.lock().unwrap();
        Ok(7)
    });
    assert!(job.poll().is_none());
    drop(held);
    assert_eq!(job.wait(), Ok(7));

    let stopped = Arc::new(AtomicBool::new(false));
    let seen = stopped.clone();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let job = Job::start(move |stop| {
        wait.recv().unwrap();
        seen.store(stop.load(Ordering::SeqCst), Ordering::SeqCst);
        Ok(())
    });
    assert_eq!(format!("{job:?}"), "Job");
    drop(job);
    go.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !stopped.load(Ordering::SeqCst) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(stopped.load(Ordering::SeqCst));
}

#[test]
fn work_that_panics_is_reported_as_an_error() {
    let job = Job::<()>::start(|_| panic!("boom"));
    let deadline = Instant::now() + Duration::from_secs(5);
    let answer = loop {
        if let Some(answer) = job.poll() {
            break answer;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(answer, Err("The work stopped unexpectedly".into()));
    assert_eq!(
        Job::<()>::start(|_| panic!("boom")).wait(),
        Err("The work stopped unexpectedly".into())
    );
}
