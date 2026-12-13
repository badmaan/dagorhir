//! Bound concurrent file reads independently of decompression workers.

use std::sync::{Condvar, Mutex, OnceLock};

struct ReadLimit {
    available: Mutex<usize>,
    ready: Condvar,
}

pub(super) struct Permit(&'static ReadLimit);

pub(super) fn acquire() -> Option<Permit> {
    static LIMIT: OnceLock<Option<ReadLimit>> = OnceLock::new();
    let limit = LIMIT.get_or_init(|| {
        let value = std::env::var("LARP_DSTORAGE_FILE_READS").ok()?;
        if value.trim().eq_ignore_ascii_case("off") {
            return None;
        }
        let Ok(count @ 1..=64) = value.trim().parse::<usize>() else {
            tracing::warn!(%value, "dstorage: LARP_DSTORAGE_FILE_READS must be between 1 and 64");
            return None;
        };
        tracing::info!(count, "dstorage: concurrent archive and decoded-cache reads limited");
        Some(ReadLimit { available: Mutex::new(count), ready: Condvar::new() })
    }).as_ref()?;

    let available = limit.available.lock().unwrap_or_else(|e| e.into_inner());
    let mut available = if *available == 0 {
        let _zone = larp_tracy::zone!("dstorage: wait for a file-read slot");
        limit
            .ready
            .wait_while(available, |available| *available == 0)
            .unwrap_or_else(|e| e.into_inner())
    } else {
        available
    };
    *available -= 1;
    Some(Permit(limit))
}

impl Drop for Permit {
    fn drop(&mut self) {
        *self.0.available.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.0.ready.notify_one();
    }
}
