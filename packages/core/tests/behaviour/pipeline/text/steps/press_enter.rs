use super::{raw_mode, run, run_in};
use speechify_core::context::Category;
use speechify_core::pipeline::text::{CleanStep, Part};
use speechify_core::settings::Settings;

fn on() -> Settings {
    Settings {
        press_enter: true,
        ..Settings::default()
    }
}

#[test]
fn a_trailing_press_enter_is_taken_off_and_asked_for() {
    let (text, context) = run(CleanStep::PressEnter, on(), "search for flights, press enter.");
    assert_eq!(text, "search for flights");
    assert!(context.press_enter);
    assert_eq!((context.spoken.as_str(), context.words), ("search for flights", 3));
}

#[test]
fn press_enter_alone_leaves_nothing_to_type() {
    let (text, context) = run(CleanStep::PressEnter, on(), "Press Enter");
    assert_eq!((text.as_str(), context.press_enter), ("", true));
    assert_eq!((context.spoken.as_str(), context.words), ("", 0));
}

#[test]
fn press_enter_is_kept_as_words_when_the_setting_is_off_or_it_is_not_at_the_end() {
    for (settings, said) in [
        (Settings::default(), "search for flights, press enter."),
        (on(), "press enter to continue"),
        (on(), "I will express enter as a word"),
    ] {
        let (text, context) = run(CleanStep::PressEnter, settings, said);
        assert_eq!(text, said);
        assert!(!context.press_enter);
        assert_eq!(context.spoken, said);
    }
}

#[test]
fn only_the_last_block_of_a_dictation_can_press_enter() {
    let said = "and that is all, press enter";
    let early = Part::Block { said: 40, last: false };
    let (text, context) = run_in(CleanStep::PressEnter, on(), early, Category::Other, said);
    assert_eq!((text.as_str(), context.press_enter), (said, false));
    let last = Part::Block { said: 40, last: true };
    let (text, context) = run_in(CleanStep::PressEnter, on(), last, Category::Other, said);
    assert_eq!((text.as_str(), context.press_enter), ("and that is all", true));
}

#[test]
fn press_enter_works_in_terminals_and_raw_mode() {
    let mut settings = raw_mode();
    settings.press_enter = true;
    let (text, context) = run_in(
        CleanStep::PressEnter,
        settings,
        Part::Dictation,
        Category::Terminal,
        "git status press enter",
    );
    assert_eq!((text.as_str(), context.press_enter), ("git status", true));
}
