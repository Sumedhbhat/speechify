use crate::shortcuts::Bind;
use serde::Serialize;

mod busy;
mod held;
mod idle;
mod locked;
mod tap_wait;

pub const TAP_MS: u64 = 500;
#[cfg_attr(feature = "fakes", visibility::make(pub))]
const LATE_MS: u64 = crate::shortcuts::SETTLE_MS + 100;
pub const WARN_MS: u64 = 19 * 60_000;
pub const LIMIT_MS: u64 = 20 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Down(Bind),
    Up(Bind),
    Released,
    BarClick,
    BarCancel,
    Undo,
    Tick,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    StillProcessing,
    LimitWarning,
    LimitReached,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Start,
    Mode { command: bool, locked: bool },
    Stop { command: bool },
    Discard { keep: bool },
    Retry,
    PasteLast,
    CopyLast,
    Notice(Notice),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    Held {
        since: u64,
        by: Bind,
        command: bool,
        warned: bool,
    },
    TapWait {
        started: u64,
        until: u64,
        command: bool,
    },
    Locked {
        started: u64,
        since: u64,
        command: bool,
        warned: bool,
    },
    Busy,
}

#[derive(Debug)]
pub struct Session {
    state: State,
    paste_pending: bool,
    copy_pending: bool,
    undoable: bool,
    echo_until: u64,
    echo_held: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            paste_pending: false,
            copy_pending: false,
            undoable: false,
            echo_until: 0,
            echo_held: false,
        }
    }

    pub fn offer_undo(&mut self) {
        self.undoable = true;
    }

    pub fn is_recording(&self) -> bool {
        !matches!(self.state, State::Idle | State::Busy)
    }

    pub fn awaits_tap(&self) -> bool {
        matches!(self.state, State::TapWait { .. })
    }

    pub fn is_busy(&self) -> bool {
        self.state == State::Busy
    }

    pub fn handle(&mut self, event: Event, now: u64) -> Vec<Effect> {
        use Bind::*;
        use Event::*;
        match (self.state, event) {
            (_, Down(PasteLast)) => {
                // Pasting while the shortcut's own keys are down would send Alt+Shift+V.
                self.paste_pending = !self.is_recording();
                vec![]
            }
            (State::Idle | State::Busy, Down(CopyLast)) => {
                self.copy_pending = true;
                vec![]
            }
            (_, Released) if self.paste_pending || self.copy_pending => {
                let copy = std::mem::take(&mut self.copy_pending).then_some(Effect::CopyLast);
                let paste = std::mem::take(&mut self.paste_pending).then_some(Effect::PasteLast);
                copy.into_iter().chain(paste).collect()
            }

            (State::Idle | State::Busy, Down(PushToTalk | HandsFree | Command)) if now < self.echo_until => vec![],
            (State::Idle | State::Busy, Up(PushToTalk | HandsFree | Command))
                if self.echo_held && now < self.echo_until =>
            {
                self.echo_held = false;
                self.echo_until = now + TAP_MS;
                vec![]
            }

            (State::Idle, _) => self.idle(event, now),
            (
                State::Held {
                    since,
                    by,
                    command,
                    warned,
                },
                _,
            ) => self.held(since, by, command, warned, event, now),
            (
                State::TapWait {
                    started,
                    until,
                    command,
                },
                _,
            ) => self.tap_wait(started, until, command, event, now),
            (
                State::Locked {
                    started,
                    since,
                    command,
                    warned,
                },
                _,
            ) => self.locked(started, since, command, warned, event, now),
            (State::Busy, _) => self.busy(event),
        }
    }

    fn cancel(&mut self) -> Vec<Effect> {
        self.state = State::Idle;
        self.undoable = true;
        vec![Effect::Discard { keep: true }, Effect::Notice(Notice::Cancelled)]
    }

    fn limit(&mut self, started: u64, command: bool, warned: bool, now: u64) -> Vec<Effect> {
        let elapsed = now.saturating_sub(started);
        if elapsed >= LIMIT_MS {
            self.state = State::Busy;
            vec![Effect::Notice(Notice::LimitReached), Effect::Stop { command }]
        } else if elapsed >= WARN_MS && !warned {
            if let State::Held { warned, .. } | State::Locked { warned, .. } = &mut self.state {
                *warned = true;
            }
            vec![Effect::Notice(Notice::LimitWarning)]
        } else {
            vec![]
        }
    }
}

fn starts(event: Event) -> bool {
    use Bind::*;
    use Event::*;
    matches!(event, Down(PushToTalk) | Down(HandsFree) | Down(Command) | BarClick)
}
