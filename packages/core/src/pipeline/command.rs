use super::dictation::record_cleanup;
use super::text::Composed;
use crate::llm::{command_prompt, vet_command, Rewriter};
use crate::trace;
use crate::Result;

pub(crate) fn rewrite_selection(
    selection: &str,
    raw: &str,
    vocabulary: &[String],
    rewriter: Option<&dyn Rewriter>,
) -> Result<Composed> {
    let rewriter = rewriter.ok_or("Command Mode needs the language model. Turn it on in Settings.")?;
    command(selection, raw, vocabulary, rewriter)
}

#[tracing::instrument(
    name = "cleanup",
    skip_all,
    fields(dictation.words, dictation.rewritten, dictation.rewrite_model)
)]
fn command(selection: &str, raw: &str, vocabulary: &[String], rewriter: &dyn Rewriter) -> Result<Composed> {
    let (system, user) = command_prompt(selection, raw, vocabulary);
    let (answer, _) = trace::ask_model(raw, || rewriter.rewrite_timed(&system, &user))?;
    let text = vet_command(&answer).ok_or("The language model returned nothing for that command")?;
    record_cleanup(&text, true, Some(rewriter));
    Ok(Composed {
        text,
        rewritten: true,
        ..Composed::default()
    })
}
