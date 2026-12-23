use speechify_core::context::{Category, Target};
use speechify_core::llm::Scripted;
use speechify_core::pipeline::compose;
use speechify_core::settings::Settings;
use speechify_core::store::Store;

#[test]
fn standalone_cleanup_tries_the_model_afresh_for_each_recording() {
    let store = Store::memory();
    let settings = Settings::default();
    let target = Target::default();
    let raw = "so the plan is to ship it on thursday morning";
    let llm = Scripted::new(vec![
        Ok("The plan is to ship it on Thursday morning.".into()),
        Err("down".into()),
        Err("down".into()),
        Err("down".into()),
    ]);
    let ideal = compose(raw, &target, Category::Work, &settings, &store, Some(&llm)).unwrap();
    assert_eq!(ideal.text, "The plan is to ship it on Thursday morning.");
    assert!(ideal.rewritten);
    for _ in 0..3 {
        let fallback = compose(raw, &target, Category::Work, &settings, &store, Some(&llm)).unwrap();
        assert_eq!(fallback.fallback.as_deref(), Some("down"));
    }
    assert_eq!(llm.seen.borrow().len(), 4);
    assert_eq!(compose("um", &target, Category::Work, &settings, &store, None), None);
}
