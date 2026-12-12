# Speechify

Push-to-talk dictation: the user holds a shortcut, speaks, and the text they meant appears in whatever app has focus.

## Dictation

**Dictation**:
One recording from shortcut press to pasted text, and what is remembered about it afterwards.
_Avoid_: Session, utterance, transcript

**Destination**:
The window the text is going to, and the category it falls into.
_Avoid_: Target app, focus

**Category**:
The kind of destination (personal, work, email, code, terminal...), which decides style and whether text is taken literally.
_Avoid_: App type, context

**Literal category**:
A category (code, terminal) where words are typed as heard, with only dictionary corrections and snippets applied.

**Raw mode**:
The setting where cleanup is off: only dictionary corrections and snippets change the words.
_Avoid_: No-cleanup mode

**Spoken words**:
What the user said, after a trailing "press enter" is removed and restarts are repaired; what the language model is asked to clean up.
_Avoid_: Raw text, heard text

**Piece**:
A stretch of a recording recognised at a pause while the user is still speaking.
_Avoid_: Chunk, segment

**Block**:
At least 40 recognised words ending in a full sentence, cleaned up while the user goes on speaking.
_Avoid_: Paragraph, piece

**Event**:
Something that happens to a dictation from outside: a shortcut pressed or let go, a click on the bar, the clock ticking, or processing finishing.
_Avoid_: Input, message

**Effect**:
What the dictation asks the app to do in answer to an event: start or stop recording, switch mode, discard the recording, retry, paste or copy the last dictation, or show a notice.
_Avoid_: Action, side effect

## Pipeline

**Pipeline**:
Everything that turns a dictation's audio into the text to paste, as three stages run in order.

**Stage**:
One of the pipeline's three kinds of work: audio to audio, audio to text, and text to text.
_Avoid_: Hook, phase

**Step**:
One self-contained piece of work within a stage, run in priority order with the stage's other steps.
_Avoid_: Pass, rule, handler

**Priority**:
A step's place in its stage; lower runs first.
_Avoid_: Order, rank

**Scope**:
Whether a text step runs on each block and on a dictation cleaned in one go (part scope), or once on the joined blocks (whole scope).

**Part**:
What the part-scope steps are cleaning: a dictation cleaned in one go (`Part::Dictation`) or one block (`Part::Block`).
_Avoid_: Whole (which is the scope of the joined blocks)

**Factory**:
What a step registers: how to build the step from the services.
_Avoid_: Provider, builder

**Service**:
Something steps are built from and depend on, such as settings, the vocabulary or the language model.
_Avoid_: Dependency, engine

**Vocabulary**:
The dictionary corrections, snippets, terms and worked examples, as read when a part of a dictation is cleaned up.
_Avoid_: Dictionary (which is only the corrections and terms)

**Fallback**:
The reason the rule-based text was used when the language model was asked but its answer was not.

**Fixes**:
The number of changes the steps made to a dictation, shown in insights.
_Avoid_: Edits, corrections

**Step record**:
A step's start, duration, whether it changed its input, and, when it did, the text before and after (sample counts for an audio step), kept with the dictation.
_Avoid_: Log, trace (which is the coarser timing of whole stages)

**Teacher**:
The nightly review, which re-recognises the day's dictations with a larger model and learns from the differences; it has its own pipeline.
_Avoid_: Nightly job, trainer
