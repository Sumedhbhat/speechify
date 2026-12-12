use super::{starts, Effect, Event, Session, State, LATE_MS};
use crate::shortcuts::Bind;

impl Session {
    pub(super) fn tap_wait(&mut self, started: u64, until: u64, command: bool, event: Event, now: u64) -> Vec<Effect> {
        use Bind::*;
        use Event::*;
        let starts = starts(event);
        match event {
            _ if starts && now >= until => {
                self.state = State::Idle;
                let mut effects = vec![Effect::Discard { keep: false }];
                effects.extend(self.handle(event, now));
                effects
            }
            _ if starts => {
                self.state = State::Locked {
                    started,
                    since: now,
                    command,
                    warned: false,
                };
                vec![Effect::Mode { command, locked: true }]
            }
            Tick if now >= until + LATE_MS => {
                self.state = State::Idle;
                vec![Effect::Discard { keep: false }]
            }
            Down(Cancel) | BarCancel => self.cancel(),
            _ => vec![],
        }
    }
}
