use super::live::Draft;
use crate::llm::{command_prompt, vet_command, Rewriter};
use crate::store::Dictation;
use crate::trace::{self, Detail, Stage, Timed};
use crate::Result;
use std::time::Instant;

pub(crate) fn rewrite_selection(
    selection: &str,
    record: &mut Dictation,
    vocabulary: &[String],
    rewriter: Option<&dyn Rewriter>,
    draft: &mut Draft,
) -> Result<()> {
    let rewriter = rewriter.ok_or("Command Mode needs the language model. Turn it on in Settings.")?;
    let (system, user) = command_prompt(selection, &record.raw, vocabulary);
    let asked = Instant::now();
    let answered = rewriter.rewrite_timed(&system, &user);
    let call = Timed::since(Stage::Model, asked).with(Detail {
        words: trace::words(&record.raw),
        model: answered.as_ref().ok().map(|(_, model)| *model),
        ..Detail::default()
    });
    draft.mark(call);
    draft.mark(Timed::since(Stage::Cleanup, asked));
    let (answer, _) = answered?;
    record.rewrite_ms = asked.elapsed().as_millis() as u32;
    record.text = vet_command(&answer).ok_or("The language model returned nothing for that command")?;
    record.rewritten = true;
    Ok(())
}
