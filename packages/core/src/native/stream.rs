use super::engine::Engine;
use super::status::{explain, STOPPED, TOO_LONG};
use super::words::group;
use crate::asr::Streamed;
use crate::Result;
use transcribe_cpp::{CancelToken, RunOptions, Session, Stream, StreamText};

// A stream exclusively borrows its session across multiple worker jobs.
// Dropping it resets the decoder before we reuse the same session.
#[ouroboros::self_referencing]
pub(super) struct Active {
    session: Session,
    stop: CancelToken,
    #[borrows(mut session)]
    #[covariant]
    stream: Stream<'this>,
}

impl From<StreamText> for Streamed {
    fn from(text: StreamText) -> Self {
        Self {
            settled: text.committed,
            full: text.full,
        }
    }
}

impl Engine {
    pub(super) fn idle(&mut self) -> &mut Session {
        if let Some(active) = self.stream.take() {
            self.session = Some(active.into_heads().session);
        }
        self.session.as_mut().expect("the stream returned its session")
    }

    pub(super) fn begin(&mut self, run: &RunOptions, stop: &CancelToken) -> Result<()> {
        if stop.is_cancelled() {
            return Err(STOPPED.into());
        }
        self.idle().set_cancel_token(stop);
        self.heard.clear();
        let session = self.session.take().expect("idle session");
        match Active::try_new_or_recover(session, stop.clone(), |session| {
            session.stream(run, &Default::default())
        }) {
            Ok(active) => {
                self.stream = Some(active);
                Ok(())
            }
            Err((error, heads)) => {
                self.session = Some(heads.session);
                Err(explain(error))
            }
        }
    }

    pub(super) fn step(&mut self, audio: Option<&[f32]>) -> Result<Streamed> {
        let active = self
            .stream
            .as_mut()
            .ok_or("No speech is being recognised as it comes")?;
        if active.borrow_stop().is_cancelled() {
            self.idle();
            return Err(STOPPED.into());
        }
        let result = active.with_stream_mut(|stream| {
            match audio {
                Some([]) => {}
                Some(samples) => {
                    stream.feed(samples)?;
                }
                None => {
                    stream.finalize()?;
                }
            }
            Ok(stream.text().into())
        });
        if result.is_err() {
            self.idle();
        }
        let text = result.map_err(explain)?;
        if audio.is_none() {
            let tokens = active_tokens(self.stream.as_ref().expect("finished stream"));
            self.heard = group(tokens);
            return complete(text, self.idle().was_truncated());
        }
        Ok(text)
    }
}

// The decoder may finalize successfully even after hitting its output limit.
#[cfg_attr(feature = "fakes", visibility::make(pub))]
pub(super) fn complete(text: Streamed, truncated: bool) -> Result<Streamed> {
    if truncated {
        return Err(TOO_LONG.into());
    }
    Ok(text)
}

fn active_tokens(active: &Active) -> impl Iterator<Item = (String, f32)> {
    active
        .borrow_stream()
        .snapshot()
        .tokens
        .into_iter()
        .map(|t| (t.text, t.p))
}
