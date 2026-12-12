#[derive(Debug, Default)]
pub struct RewriteCircuit {
    failures: u32,
    pub retry_at_ms: u64,
}

impl RewriteCircuit {
    pub fn failures(&self) -> u32 {
        self.failures
    }

    pub fn cooling(&self, now_ms: u64) -> bool {
        now_ms < self.retry_at_ms
    }

    pub(crate) fn record(&mut self, now_ms: u64, success: bool) {
        if success {
            self.failures = 0;
            self.retry_at_ms = 0;
        } else {
            self.failures = self.failures.saturating_add(1);
            if self.failures >= 2 {
                self.retry_at_ms = now_ms.saturating_add(60_000);
            }
        }
    }
}
