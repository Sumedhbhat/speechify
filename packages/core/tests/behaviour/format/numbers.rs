use speechify_core::format::numbers::*;
use speechify_core::format::Edits;
use speechify_core::settings::NumberSystem;

fn run(text: &str) -> String {
    apply(text, NumberSystem::Indian, &mut Edits::default())
}

#[test]
fn groups_in_both_systems() {
    assert_eq!(group_digits(2024, NumberSystem::Indian), "2024");
    assert_eq!(group_digits(250000, NumberSystem::Indian), "2,50,000");
    assert_eq!(group_digits(12345678, NumberSystem::Indian), "1,23,45,678");
    assert_eq!(group_digits(12345678, NumberSystem::International), "12,345,678");
    assert_eq!(
        regroup("It cost 250,000 and 1,200.", NumberSystem::Indian),
        "It cost 2,50,000 and 1200."
    );
    assert_eq!(
        regroup("It cost 2,50,000.", NumberSystem::International),
        "It cost 250,000."
    );
    assert_eq!(
        regroup("1,234,567,890,123,456", NumberSystem::Indian),
        "1,234,567,890,123,456"
    );
}

#[test]
fn converts_spoken_numbers() {
    assert_eq!(run("twenty five people"), "25 people");
    assert_eq!(run("twenty-five well-known people"), "25 well-known people");
    assert_eq!(run("one hundred and fifty items"), "150 items");
    assert_eq!(run("two lakh fifty thousand"), "2,50,000");
    assert_eq!(run("three crore twenty lakh"), "3,20,00,000");
    assert_eq!(run("fifty thousand, maybe more"), "50,000, maybe more");
    assert_eq!(run("2 lakh 50 thousand"), "2,50,000");
    assert_eq!(run("one thousand and five"), "1005");
}

#[test]
fn keeps_round_lakh_and_crore_in_words() {
    assert_eq!(run("five lakh"), "5 lakh");
    assert_eq!(run("twelve crores"), "12 crore");
    assert_eq!(
        run("two million users and three billion rows"),
        "2 million users and 3 billion rows"
    );
    assert_eq!(run("two point five lakh"), "2.5 lakh");
}

#[test]
fn leaves_small_and_ordinary_numbers_alone() {
    assert_eq!(run("one of the two options"), "one of the two options");
    assert_eq!(run("the twenty first century"), "the twenty first century");
    assert_eq!(run("in 2024 we had 15 people"), "in 2024 we had 15 people");
    assert_eq!(
        run("a hundred times and thousand thanks"),
        "a hundred times and thousand thanks"
    );
    assert_eq!(run("one, two, three"), "one, two, three");
    assert_eq!(run("bread and butter"), "bread and butter");
}

#[test]
fn years_decimals_and_digit_strings() {
    assert_eq!(run("in nineteen ninety nine"), "in 1999");
    assert_eq!(run("by twenty twenty six."), "by 2026.");
    assert_eq!(run("version three point one four"), "version 3.14");
    assert_eq!(run("three point of view"), "three point of view");
    assert_eq!(run("call nine eight four five zero one"), "call 984501");
    assert_eq!(run("ten twenty"), "10 20");
    assert_eq!(run("twenty, twenty six"), "20, 26");
}

#[test]
fn units_and_currency() {
    assert_eq!(run("five percent"), "5%");
    assert_eq!(run("12.5 percent growth"), "12.5% growth");
    assert_eq!(run("five hundred rupees"), "₹500");
    assert_eq!(run("3 lakh rupees"), "₹3 lakh");
    assert_eq!(run("twenty dollars."), "$20.");
    assert_eq!(run("one rupee"), "₹1");
}

#[test]
fn counts_conversions_and_keeps_lines() {
    let mut edits = Edits::default();
    let out = apply("twenty\nthirty one", NumberSystem::International, &mut edits);
    assert_eq!(out, "20\n31");
    assert_eq!(edits.numbers, 2);
    assert!(is_number_word("lakh") && is_number_word("hundred") && !is_number_word("many"));
}

#[test]
fn overflowing_numbers_keep_the_complete_spoken_run() {
    for raw in [
        "999999999999 billion",
        "18446744073 billion 710 million",
        "18446744073 billion 709 million 551 thousand 616",
        "999999999999 billion fifty thousand",
    ] {
        assert_eq!(run(raw), raw);
    }
    assert_eq!(
        run("18446744073 billion 709 million 551 thousand 615"),
        "1,84,46,74,40,73,70,95,51,615"
    );
}
