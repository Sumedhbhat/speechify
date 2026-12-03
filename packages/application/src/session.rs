//! The dictation state machine: hold, tap, double-tap lock, cancel, limits.

use crate::hotkey::Bind;
use serde::Serialize;

/// A press shorter than this is a tap, not a dictation.
pub const TAP_MS: u64 = 500;
const LATE_MS: u64 = crate::hotkey::SETTLE_MS + 100;
/// The user is warned here and stopped a minute later.
pub const WARN_MS: u64 = 19 * 60_000;
pub const LIMIT_MS: u64 = 20 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Down(Bind),
    Up(Bind),
    /// All keys are up.
    Released,
    /// The bar was clicked at rest, or its stop button while recording.
    BarClick,
    BarCancel,
    /// Undo on the "cancelled" notice.
    Undo,
    /// Time passed.
    Tick,
    /// Transcription and pasting finished.
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    /// "Flow is still processing your last dictation."
    StillProcessing,
    LimitWarning,
    LimitReached,
    /// Cancelled, with an Undo offer.
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Open the microphone.
    Start,
    /// The mode changed; the bar should show it.
    Mode {
        command: bool,
        locked: bool,
    },
    /// Close the microphone and transcribe.
    Stop {
        command: bool,
    },
    /// Close the microphone and drop the audio. `keep` holds it for Undo.
    Discard {
        keep: bool,
    },
    /// Transcribe the audio kept by the last cancel.
    Retry,
    PasteLast,
    CopyLast,
    Notice(Notice),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    /// The shortcut `by` is held down.
    Held {
        since: u64,
        by: Bind,
        command: bool,
        warned: bool,
    },
    /// A tap happened; a second press before `until` locks hands-free.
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

    /// Lets Undo retry a recording the app kept after a failure.
    pub fn offer_undo(&mut self) {
        self.undoable = true;
    }

    pub fn is_recording(&self) -> bool {
        !matches!(self.state, State::Idle | State::Busy)
    }

    /// A tap is waiting to see whether a second press makes it a double-tap.
    pub fn awaits_tap(&self) -> bool {
        matches!(self.state, State::TapWait { .. })
    }

    pub fn is_busy(&self) -> bool {
        self.state == State::Busy
    }

    /// Advances the machine. `now` is a monotonic clock in milliseconds.
    pub fn handle(&mut self, event: Event, now: u64) -> Vec<Effect> {
        use Bind::*;
        use Event::*;
        let starts = matches!(event, Down(PushToTalk) | Down(HandsFree) | Down(Command) | BarClick);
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
            (State::Idle, Down(by @ (PushToTalk | Command))) => {
                let command = by == Command;
                self.state = State::Held {
                    since: now,
                    by,
                    command,
                    warned: false,
                };
                vec![Effect::Start, Effect::Mode { command, locked: false }]
            }
            (State::Idle, Down(HandsFree) | BarClick) => {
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
            (State::Idle, Undo) if self.undoable => {
                self.undoable = false;
                self.state = State::Busy;
                vec![Effect::Retry]
            }

            (State::Held { since, by, warned, .. }, Down(Command)) => {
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
            (
                State::Held {
                    since, command, warned, ..
                },
                Down(HandsFree),
            ) => {
                self.state = State::Locked {
                    started: since,
                    since: now,
                    command,
                    warned,
                };
                vec![Effect::Mode { command, locked: true }]
            }
            (State::Held { since, by, command, .. }, Up(released)) if released == by => {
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

            (State::TapWait { until, .. }, _) if starts && now >= until => {
                self.state = State::Idle;
                let mut effects = vec![Effect::Discard { keep: false }];
                effects.extend(self.handle(event, now));
                effects
            }
            (State::TapWait { started, command, .. }, _) if starts => {
                self.state = State::Locked {
                    started,
                    since: now,
                    command,
                    warned: false,
                };
                vec![Effect::Mode { command, locked: true }]
            }
            (State::TapWait { until, .. }, Tick) if now >= until + LATE_MS => {
                // A stray tap: nothing was meant, nothing is kept.
                self.state = State::Idle;
                vec![Effect::Discard { keep: false }]
            }

            (State::Locked { since, command, .. }, _) if starts => {
                self.echo_until = now + TAP_MS;
                self.echo_held = true;
                if now.saturating_sub(since) < TAP_MS {
                    self.cancel()
                } else {
                    self.state = State::Busy;
                    vec![Effect::Stop { command }]
                }
            }

            (State::Held { .. } | State::TapWait { .. } | State::Locked { .. }, Down(Cancel) | BarCancel) => {
                self.cancel()
            }

            (
                State::Held {
                    since: started,
                    command,
                    warned,
                    ..
                }
                | State::Locked {
                    started,
                    command,
                    warned,
                    ..
                },
                Tick,
            ) => {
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

            (State::Busy, _) if starts => vec![Effect::Notice(Notice::StillProcessing)],
            (State::Busy, Finished) => {
                self.state = State::Idle;
                vec![]
            }
            _ => vec![],
        }
    }

    fn cancel(&mut self) -> Vec<Effect> {
        self.state = State::Idle;
        self.undoable = true;
        vec![Effect::Discard { keep: true }, Effect::Notice(Notice::Cancelled)]
    }
}

#[cfg(test)]
#[path = "../tests/unit/session.rs"]
mod tests;
