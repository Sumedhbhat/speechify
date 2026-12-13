use crate::llm::{command_prompt, vet_command, Rewriter};
use crate::store::Dictation;
use crate::trace;
use crate::Result;

pub(crate) fn rewrite_selection(
    selection: &str,
    record: &mut Dictation,
    vocabulary: &[String],
    rewriter: Option<&dyn Rewriter>,
) -> Result<()> {
    let rewriter = rewriter.ok_or("Command Mode needs the language model. Turn it on in Settings.")?;
    let answer = command(selection, &record.raw, vocabulary, rewriter)?;
    record.text = vet_command(&answer).ok_or("The language model returned nothing for that command")?;
    record.rewritten = true;
    Ok(())
}

#[tracing::instrument(name = "cleanup", skip_all)]
fn command(selection: &str, raw: &str, vocabulary: &[String], rewriter: &dyn Rewriter) -> Result<String> {
    let (system, user) = command_prompt(selection, raw, vocabulary);
    let (answer, _) = trace::ask_model(raw, || rewriter.rewrite_timed(&system, &user))?;
    Ok(answer)
}
