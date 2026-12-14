use crate::format;
use crate::pipeline::compose::{conclude, services, spoken_words, Destination};
use crate::pipeline::text::{CleanStep, Composed, Part, TextContext};
use crate::pipeline::DICTATION_CLEANER;
use crate::services::RewriteCircuit;
use regex::Regex;
use std::sync::LazyLock;

pub(crate) fn join_blocks<'a>(blocks: impl Iterator<Item = (&'a str, &'a str)>, literal: bool) -> String {
    static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+\.|-) ").unwrap());
    let mut joined = String::new();
    for (raw, block) in blocks.filter(|(_, block)| !block.is_empty()) {
        if !joined.is_empty() {
            let previous = joined.lines().last().unwrap_or_default();
            let spoken = if literal { None } else { format::leading_break(raw) };
            joined.push_str(spoken.unwrap_or(if ITEM.is_match(block) || ITEM.is_match(previous) { "\n" } else { " " }));
        }
        joined.push_str(block);
    }
    joined
}

pub(crate) fn finish_blocks(
    mut blocks: Vec<(String, Composed)>,
    rest: &[String],
    to: &Destination,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
) -> Option<Composed> {
    let literal = to.category.literal();
    let before = join_blocks(
        blocks.iter().map(|(raw, block)| (raw.as_str(), block.text.as_str())),
        literal,
    );
    let rest = rest.join(" ");
    let said = blocks.iter().map(|(raw, _)| raw.split_whitespace().count()).sum();
    let words = spoken_words(&rest, to);
    let services = services(to, circuit.cooling(now_ms), words, said);
    let part = Part::Block { said, last: true };
    let context = TextContext::new(part, &before, to.target, to.category);
    let cleaned = DICTATION_CLEANER.clean(&rest, context, &services);
    let last = conclude(cleaned, &services.vocabulary, to, (circuit, now_ms), false);
    let press_enter = last.as_ref().is_some_and(|block| block.press_enter);
    if let Some(last) = last {
        blocks.push((rest, last));
    }
    let joined = join_blocks(
        blocks.iter().map(|(raw, block)| (raw.as_str(), block.text.as_str())),
        literal,
    );
    let mut context = TextContext::new(Part::Dictation, "", to.target, to.category);
    context.hear(&joined);
    let text = CleanStep::JoinedStyle.apply(joined, &mut context, &services);
    let fired: Vec<_> = blocks
        .iter()
        .flat_map(|(_, block)| block.fired.iter().copied())
        .collect();
    let _ = to.store.record_origin_hits(&fired);
    let kept = !text.is_empty() || press_enter;
    kept.then(|| Composed {
        text,
        press_enter,
        rewritten: blocks.iter().any(|(_, block)| block.rewritten),
        fixes: blocks.iter().map(|(_, block)| block.fixes).sum(),
        fallback: blocks.into_iter().rev().find_map(|(_, block)| block.fallback),
        fired: vec![],
    })
}
