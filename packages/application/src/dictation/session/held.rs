use super::{Effect, Event, Session, State, TAP_MS};
use crate::shortcuts::Bind;

impl Session {
    pub(super) fn held(
        &mut self,
        since: u64,
        by: Bind,
        command: bool,
        warned: bool,
        event: Event,
        now: u64,
    ) -> Vec<Effect> {
        use Bind::*;
        use Event::*;
        match event {
            Down(Command) => {
                self.state = State::Held {
                    since,
                    by,
                    command: true,
                    warned,
                };
                vec![Effect::Mode {
                    command: true,
                    locked: false,
                }]
            }
            Down(HandsFree) => {
                self.state = State::Locked {
                    started: since,
                    since: now,
                    command,
                    warned,
                };
                vec![Effect::Mode { command, locked: true }]
            }
            Up(released) if released == by => {
                if now.saturating_sub(since) < TAP_MS {
                    self.state = State::TapWait {
                        started: since,
                        until: now + TAP_MS,
                        command,
                    };
                    vec![]
                } else {
                    self.state = State::Busy;
                    vec![Effect::Stop { command }]
                }
            }
            Down(Cancel) | BarCancel => self.cancel(),
            Tick => self.limit(since, command, warned, now),
            _ => vec![],
        }
    }
}
