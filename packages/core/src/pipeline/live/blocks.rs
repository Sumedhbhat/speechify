use crate::format;
use crate::pipeline::compose::{compose_with, services, spoken_words, CleanedPart, Destination};
use crate::pipeline::text::{Composed, Part, Scope, TextChain, TextContext, TextStepFactory, Where};
use crate::services::RewriteCircuit;
use regex::Regex;
use std::sync::LazyLock;

#[cfg_attr(feature = "fakes", visibility::make(pub))]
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
    blocks: Vec<(String, Composed)>,
    rest: &[String],
    to: &Destination,
    (circuit, now_ms): (&mut RewriteCircuit, u64),
    factories: &[&'static TextStepFactory],
) -> CleanedPart {
    let literal = to.category.literal();
    let before = join_blocks(
        blocks.iter().map(|(raw, block)| (raw.as_str(), block.text.as_str())),
        literal,
    );
    let rest = rest.join(" ");
    let said = blocks.iter().map(|(raw, _)| raw.split_whitespace().count()).sum();
    let words = spoken_words(&rest, to, true);
    let services = services(to, circuit.cooling(now_ms), words, said);
    let at = Where {
        part: Part::Block { said, last: true },
        before: &before,
        target: to.target,
        category: to.category,
        record_steps: true,
    };
    let last = compose_with(&rest, &at, to, &services, (circuit, now_ms), factories);
    let mut composed = last.composed.clone().unwrap_or_default();
    let all: Vec<(&str, &Composed)> = blocks
        .iter()
        .map(|(raw, block)| (raw.as_str(), block))
        .chain(last.composed.as_ref().map(|block| (rest.as_str(), block)))
        .collect();
    let joined = join_blocks(all.iter().map(|(raw, block)| (*raw, block.text.as_str())), literal);
    let mut steps = last.steps;
    let mut context = TextContext::new(Part::Dictation, "", to.target, to.category);
    context.hear(&joined);
    composed.text = TextChain::build(factories, &services).run(Scope::Whole, joined, &mut context, Some(&mut steps));
    let mut fired: Vec<(bool, i64)> = all.iter().flat_map(|(_, block)| block.fired.iter().copied()).collect();
    fired.extend(services.vocabulary.rules.origins_of(&context.fired));
    let _ = to.store.record_origin_hits(&fired);
    composed.fired.clear();
    composed.rewritten = all.iter().any(|(_, block)| block.rewritten);
    composed.fixes = all.iter().map(|(_, block)| block.fixes).sum::<u32>() + context.edits.total();
    composed.fallback = all.iter().rev().find_map(|(_, block)| block.fallback.clone());
    let kept = !composed.text.is_empty() || composed.press_enter;
    CleanedPart {
        composed: kept.then_some(composed),
        asked: last.asked,
        steps,
    }
}
