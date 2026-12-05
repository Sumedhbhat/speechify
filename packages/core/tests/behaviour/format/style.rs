use speechify_core::format::style::*;
use speechify_core::settings::Style;

#[test]
fn formal_closes_sentences_only() {
    assert_eq!(
        apply_style("See you at the office", Style::Formal),
        "See you at the office."
    );
    assert_eq!(apply_style("Sounds good", Style::Formal), "Sounds good");
    assert_eq!(apply_style("Really?", Style::Formal), "Really?");
    assert_eq!(
        apply_style("Buy:\n1. Milk\n2. Tea leaves today", Style::Formal),
        "Buy:\n1. Milk\n2. Tea leaves today"
    );
}

#[test]
fn casual_drops_the_last_full_stop_on_short_messages() {
    assert_eq!(
        apply_style("On my way. See you soon.", Style::Casual),
        "On my way. See you soon"
    );
    assert_eq!(apply_style("Wait...", Style::Casual), "Wait...");
    assert_eq!(apply_style("Really?", Style::Casual), "Really?");
    let long = "A b. ".repeat(11);
    assert_eq!(apply_style(long.trim(), Style::Casual), long.trim());
    assert_eq!(apply_style("- Milk.", Style::Casual), "- Milk.");
}

#[test]
fn very_casual_lowercases_starts_but_not_names() {
    assert_eq!(
        apply_style("Hey. I'm late. Tell Asha I said hi.", Style::VeryCasual),
        "hey. I'm late. tell Asha I said hi"
    );
    assert_eq!(
        apply_style("NASA called. GitHub is down.\nOk", Style::VeryCasual),
        "NASA called. GitHub is down.\nok"
    );
    assert_eq!(apply_style("1. Milk\n2. Tea", Style::VeryCasual), "1. Milk\n2. Tea");
    assert_eq!(apply_style("\"Yes\" he said", Style::VeryCasual), "\"yes\" he said");
}

#[test]
fn excited_ends_on_an_exclamation() {
    assert_eq!(apply_style("That works.", Style::Excited), "That works!");
    assert_eq!(apply_style("That works", Style::Excited), "That works!");
    assert_eq!(apply_style("Does it?", Style::Excited), "Does it?");
    assert_eq!(apply_style("Hmm...", Style::Excited), "Hmm...");
    assert_eq!(apply_style("- A\n- B", Style::Excited), "- A\n- B");
}

#[test]
fn very_casual_handles_multibyte_sentence_starts() {
    assert_eq!(
        apply_style("École demain. Über alles.\nİstanbul tomorrow.", Style::VeryCasual),
        "école demain. über alles.\ni\u{307}stanbul tomorrow"
    );
}
