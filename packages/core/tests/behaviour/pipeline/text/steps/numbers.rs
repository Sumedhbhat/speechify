use super::run;
use speechify_core::pipeline::text::steps::NUMBERS;
use speechify_core::settings::{NumberSystem, Settings};

fn counting(numbers: NumberSystem) -> Settings {
    Settings {
        numbers,
        ..Settings::default()
    }
}

#[test]
fn spoken_numbers_become_digits_in_the_chosen_system() {
    let (text, context) = run(
        &NUMBERS,
        counting(NumberSystem::Indian),
        "two lakh fifty thousand people",
    );
    assert_eq!(text, "2,50,000 people");
    assert_eq!((context.edits.numbers, context.edits.total()), (1, 1));
    let (text, _) = run(
        &NUMBERS,
        counting(NumberSystem::International),
        "two hundred fifty thousand people",
    );
    assert_eq!(text, "250,000 people");
}

#[test]
fn small_ordinary_numbers_stay_words() {
    let said = "one of the two options";
    let (text, context) = run(&NUMBERS, Settings::default(), said);
    assert_eq!(text, said);
    assert_eq!(context.edits.total(), 0);
}
