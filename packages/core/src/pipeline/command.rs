use crate::llm::{command_prompt, vet_command, Rewriter};
use crate::store::Dictation;
use crate::trace::{self, Stage};
use crate::Result;

pub(crate) fn rewrite_selection(
    selection: &str,
    record: &mut Dictation,
    vocabulary: &[String],
    rewriter: Option<&dyn Rewriter>,
) -> Result<()> {
    let rewriter = rewriter.ok_or("Command Mode needs the language model. Turn it on in Settings.")?;
    let (system, user) = command_prompt(selection, &record.raw, vocabulary);
    let cleaning = trace::stage(Stage::Cleanup).entered();
    let answered = trace::ask_model(&record.raw, || rewriter.rewrite_timed(&system, &user));
    drop(cleaning);
    let (answer, _) = answered?;
    record.text = vet_command(&answer).ok_or("The language model returned nothing for that command")?;
    record.rewritten = true;
    Ok(())
}
