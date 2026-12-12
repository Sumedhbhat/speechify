use super::NOW;
use speechify_core::context::{Category, Target};
use speechify_core::llm::Scripted;
use speechify_core::pipeline::{compose, teacher};
use speechify_core::settings::Settings;
use speechify_core::store::Store;

#[test]
fn the_teacher_cleans_a_dictation_the_way_it_was_cleaned_when_it_was_typed() {
    let store = Store::memory();
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    let settings = Settings {
        press_enter: true,
        ..Settings::default()
    };
    let target = Target::default();
    for (raw, category) in [
        ("um tell sumit the color is fine", Category::Personal),
        ("um tell sumit the color is fine", Category::Work),
        ("git status sumit", Category::Terminal),
        ("send it now press enter", Category::Other),
    ] {
        let nightly = teacher::compose(raw, &target, category, &settings, &store, None);
        let typed = compose(raw, &target, category, &settings, &store, None);
        assert_eq!(nightly, typed, "{raw}");
    }
    assert_eq!(store.dictionary().unwrap()[0].hits, 6);
}

#[test]
fn the_teacher_asks_its_own_model_and_falls_back_to_rules() {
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
    let ideal = teacher::compose(raw, &target, Category::Work, &settings, &store, Some(&llm)).unwrap();
    assert_eq!(ideal.text, "The plan is to ship it on Thursday morning.");
    assert!(ideal.rewritten);
    for _ in 0..3 {
        let fallback = teacher::compose(raw, &target, Category::Work, &settings, &store, Some(&llm)).unwrap();
        assert_eq!(fallback.fallback.as_deref(), Some("down"));
    }
    assert_eq!(llm.seen.borrow().len(), 4);
    assert_eq!(
        teacher::compose("um", &target, Category::Work, &settings, &store, None),
        None
    );
}
