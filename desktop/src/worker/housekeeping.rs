use super::Shared;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

const PAUSE_BETWEEN_RECORDINGS: Duration = Duration::from_millis(50);

pub(super) fn spawn(shared: Arc<Shared>) {
    std::thread::spawn(move || {
        let removed = shared.library.remove_superseded_models();
        crate::diagnostics::event("storage.models_removed", &removed.len().to_string());
        let keep_going = || {
            std::thread::sleep(PAUSE_BETWEEN_RECORDINGS);
            !shared.quitting.load(Ordering::SeqCst)
        };
        let compaction = shared.library.compact_recordings(&keep_going);
        let checkpointed = shared.library.checkpoint(&keep_going);
        crate::diagnostics::event(
            "storage.recordings_compressed",
            &format!(
                "{} converted, {} failed, {} bytes saved, log checkpointed: {checkpointed}",
                compaction.converted, compaction.failed, compaction.saved_bytes
            ),
        );
    });
}
