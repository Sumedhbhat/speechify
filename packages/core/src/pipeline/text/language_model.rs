use super::TextContext;
use crate::llm::{cleanup_prompt, vet_cleanup_after, Brief, Rewriter};
use crate::services::Services;
use crate::settings::Cleanup;
use crate::trace;

const COOLING: &str = "Language model temporarily skipped after repeated rewrite failures";
const NOT_A_CLEANUP: &str =
    "The language model's answer did not look like a cleanup, so the built-in formatter was used";

pub(super) fn rewrite(text: String, context: &mut TextContext, services: &Services) -> String {
    let Some(model) = services.rewriter else { return text };
    let rewrite = &services.settings.rewrite;
    if !rewrite.enabled || rewrite.level == Cleanup::None || context.words + context.said() < rewrite.min_words {
        return text;
    }
    if services.cooling {
        context.fallback = Some(COOLING.into());
        return text;
    }
    let answer = ask(model, context, services);
    context.answered = Some(matches!(answer, Ok(Some(_))));
    match answer {
        Ok(Some(answer)) => {
            context.discarded = answer.is_empty();
            context.rewritten = !context.discarded;
            answer
        }
        Ok(None) => {
            context.fallback = Some(NOT_A_CLEANUP.into());
            text
        }
        Err(error) => {
            context.fallback = Some(error);
            text
        }
    }
}

fn ask(model: &dyn Rewriter, context: &TextContext, services: &Services) -> crate::Result<Option<String>> {
    let settings = &services.settings;
    let brief = Brief {
        level: settings.rewrite.level,
        style: context.category.style(&settings.styles),
        category: context.category,
        spelling: settings.spelling,
        numbers: settings.numbers,
        target: &context.target,
        vocabulary: &services.vocabulary.terms,
        examples: &services.vocabulary.examples,
        before: &context.before,
    };
    let (system, user) = cleanup_prompt(&context.spoken, &brief);
    let (text, _) = trace::ask_model(&context.spoken, || model.rewrite_timed(&system, &user))?;
    Ok(vet_cleanup_after(&context.spoken, &text, &context.before))
}
