use super::{starts, Effect, Event, Session, State, TAP_MS};
use crate::shortcuts::Bind;

impl Session {
    pub(super) fn locked(
        &mut self,
        started: u64,
        since: u64,
        command: bool,
        warned: bool,
        event: Event,
        now: u64,
    ) -> Vec<Effect> {
        use Bind::*;
        use Event::*;
        match event {
            _ if starts(event) => {
                self.echo_until = now + TAP_MS;
                self.echo_held = true;
                if now.saturating_sub(since) < TAP_MS {
                    self.cancel()
                } else {
                    self.state = State::Busy;
                    vec![Effect::Stop { command }]
                }
            }
            Down(Cancel) | BarCancel => self.cancel(),
            Tick => self.limit(started, command, warned, now),
            _ => vec![],
        }
    }
}
