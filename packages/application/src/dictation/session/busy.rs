use super::{starts, Effect, Event, Notice, Session, State};

impl Session {
    pub(super) fn busy(&mut self, event: Event) -> Vec<Effect> {
        match event {
            _ if starts(event) => vec![Effect::Notice(Notice::StillProcessing)],
            Event::Finished => {
                self.state = State::Idle;
                vec![]
            }
            _ => vec![],
        }
    }
}
