use super::platform;
use arboard::Clipboard;
use std::sync::Mutex;

// Keep the X11 owner alive. The mutex protects only clipboard operations,
// never sleeps or key injection. Generations invalidate older restore jobs.
pub(super) struct Pending {
    pub(super) generation: u64,
    pub(super) text: String,
    pub(super) previous: Option<String>,
    pub(super) stamp: Option<u32>,
}

#[derive(Default)]
pub(super) struct ClipboardState {
    clipboard: Option<Clipboard>,
    pub(super) generation: u64,
    pub(super) pending: Option<Pending>,
}

static CLIPBOARD: Mutex<ClipboardState> = Mutex::new(ClipboardState {
    clipboard: None,
    generation: 0,
    pending: None,
});

pub(super) fn with_clipboard<T>(
    action: impl FnOnce(&mut ClipboardState) -> Result<T, arboard::Error>,
) -> Result<T, String> {
    let mut state = CLIPBOARD
        .lock()
        .map_err(|_| "The clipboard is unavailable.".to_string())?;
    if state.clipboard.is_none() {
        state.clipboard = Some(Clipboard::new().map_err(|e| format!("The clipboard is unavailable: {e}"))?);
    }
    action(&mut state).map_err(|e| format!("The clipboard is busy: {e}"))
}

impl ClipboardState {
    fn clipboard(&mut self) -> &mut Clipboard {
        self.clipboard.as_mut().expect("initialized by with_clipboard")
    }

    pub(super) fn text(&mut self) -> Result<Option<String>, arboard::Error> {
        match self.clipboard().get_text() {
            Ok(text) => Ok(Some(text)),
            Err(arboard::Error::ContentNotAvailable) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) fn begin(&mut self, text: &str) -> Result<u64, arboard::Error> {
        let current = self.text()?;
        let previous = previous_text(
            self.pending.as_ref(),
            self.generation,
            current,
            platform::clipboard_sequence_number(),
        );
        platform::set_transient(self.clipboard(), text)?;
        self.generation = self.generation.wrapping_add(1);
        self.pending = Some(Pending {
            generation: self.generation,
            text: text.into(),
            previous,
            stamp: platform::clipboard_sequence_number(),
        });
        Ok(self.generation)
    }

    pub(super) fn restore(&mut self, generation: u64) -> Result<(), arboard::Error> {
        if self
            .pending
            .as_ref()
            .is_none_or(|pending| pending.generation != generation)
        {
            return Ok(());
        }
        let current = self.text()?;
        let pending = self.pending.take().expect("checked above");
        if restore_matches(
            &pending,
            self.generation,
            current.as_deref(),
            platform::clipboard_sequence_number(),
        ) {
            // A text-only adapter cannot reconstruct images or other formats.
            // Leave the dictated text rather than clearing unknown contents.
            if let Some(previous) = pending.previous {
                platform::restore(self.clipboard(), previous, pending.stamp)?;
            }
        }
        Ok(())
    }
}

fn previous_text(
    pending: Option<&Pending>,
    generation: u64,
    current: Option<String>,
    stamp: Option<u32>,
) -> Option<String> {
    match pending {
        Some(pending) if restore_matches(pending, generation, current.as_deref(), stamp) => pending.previous.clone(),
        _ => current,
    }
}

pub(super) fn restore_matches(pending: &Pending, generation: u64, current: Option<&str>, stamp: Option<u32>) -> bool {
    pending.generation == generation && current == Some(pending.text.as_str()) && pending.stamp == stamp
}

pub fn copy(text: &str) -> Result<(), String> {
    with_clipboard(|state| {
        state.clipboard().set_text(text.to_string())?;
        state.generation = state.generation.wrapping_add(1);
        state.pending = None;
        Ok(())
    })
}
