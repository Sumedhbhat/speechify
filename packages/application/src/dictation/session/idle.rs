use super::{Effect, Event, Session, State};
use crate::shortcuts::Bind;

impl Session {
    pub(super) fn idle(&mut self, event: Event, now: u64) -> Vec<Effect> {
        use Bind::*;
        use Event::*;
        match event {
            Down(by @ (PushToTalk | Command)) => {
                let command = by == Command;
                self.state = State::Held {
                    since: now,
                    by,
                    command,
                    warned: false,
                };
                vec![Effect::Start, Effect::Mode { command, locked: false }]
            }
            Down(HandsFree) | BarClick => {
                self.state = State::Locked {
                    started: now,
                    since: now,
                    command: false,
                    warned: false,
                };
                vec![
                    Effect::Start,
                    Effect::Mode {
                        command: false,
                        locked: true,
                    },
                ]
            }
            Undo if self.undoable => {
                self.undoable = false;
                self.state = State::Busy;
                vec![Effect::Retry]
            }
            _ => vec![],
        }
    }
}
