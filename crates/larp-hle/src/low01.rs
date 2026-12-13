//! 0.1%-low tail-latency guards for title thread/loader/logging hot paths.
//!
//! Controlled by `LARP_THREAD_VEH_LOW01_OPT` (default ON = `1`; set `0` for A/B).
//!
//! Provides:
//! - Lock-free, zero-allocation atomic rate limiting ([`LogRateLimiter`]) for
//!   repeated title `OutputDebugString` and runtime `WARN` logs so synchronous
//!   Windows console/file log writes cannot stall title threads for 5-25 ms.
//! - Telemetry line protection ([`is_protected_telemetry_line`]) so benchmark
//!   and frame-pacing lines are never throttled.

use std::ffi::OsStr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// Parses `LARP_THREAD_VEH_LOW01_OPT`: default ON (`1`), set `0` for A/B comparison.
pub(crate) fn parse_thread_veh_low01_opt_env(val: Option<&OsStr>) -> bool {
    val.is_none_or(|v| v != "0")
}

/// Whether `LARP_THREAD_VEH_LOW01_OPT` is enabled (default ON).
#[inline]
pub(crate) fn thread_veh_low01_opt_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        parse_thread_veh_low01_opt_env(std::env::var_os("LARP_THREAD_VEH_LOW01_OPT").as_deref())
    })
}

/// Parses `LARP_WIN32_HLE_LOW01_OPT`: default ON (`1`), set `0` for A/B comparison.
pub(crate) fn parse_win32_hle_low01_opt_env(val: Option<&OsStr>) -> bool {
    val.is_none_or(|v| v != "0")
}

/// Whether `LARP_WIN32_HLE_LOW01_OPT` is enabled (default ON).
#[inline]
pub(crate) fn win32_hle_low01_opt_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        parse_win32_hle_low01_opt_env(std::env::var_os("LARP_WIN32_HLE_LOW01_OPT").as_deref())
    })
}

/// Returns `true` if `line` carries benchmark or frame-pacing telemetry that
/// must never be rate-limited.
#[inline]
#[allow(dead_code)]
pub(crate) fn is_protected_telemetry_line(line: &str) -> bool {
    line.contains("times between presents")
        || line.contains("[SPIKE]")
        || line.contains("[HITCH_HLE]")
        || line.contains("[monkey]")
        || line.contains("[frame_guard]")
        || line.contains("cardzones")
}

/// Monotonic milliseconds since first call in this process.
#[inline]
fn monotonic_ms() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let start = EPOCH.get_or_init(Instant::now);
    start.elapsed().as_millis() as u64
}

/// Lock-free fixed-window burst rate limiter backed by two atomics.
///
/// Packs `(window_id: 48 bits | count_in_window: 16 bits)` into `state` so
/// window rollovers and burst checks happen in a single CAS with zero mutexes
/// and zero heap allocations.
pub(crate) struct LogRateLimiter {
    window_ms: u64,
    burst: u16,
    /// `(window_id << 16) | count`. Initial value `u64::MAX` guarantees the
    /// first call in window 0 resets cleanly.
    state: AtomicU64,
    suppressed: AtomicU64,
}

impl LogRateLimiter {
    /// Creates a new limiter allowing at most `burst` events per `window_ms` ms.
    pub(crate) const fn new(window_ms: u64, burst: u16) -> Self {
        Self {
            window_ms,
            burst,
            state: AtomicU64::new(u64::MAX),
            suppressed: AtomicU64::new(0),
        }
    }

    /// Attempts to acquire permission to emit a log line at the current time.
    ///
    /// Returns `Some(suppressed_since_last_emit)` if allowed, or `None` if
    /// throttled (incrementing the suppressed counter).
    #[inline]
    pub(crate) fn try_acquire(&self) -> Option<u64> {
        self.try_acquire_at(monotonic_ms())
    }

    /// Deterministic version of [`Self::try_acquire`] for testing.
    pub(crate) fn try_acquire_at(&self, now_ms: u64) -> Option<u64> {
        if self.burst == 0 {
            self.suppressed.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let window_ms = self.window_ms.max(1);
        // Keep low 48 bits of window index so shifting left by 16 never truncates
        // into the count bits (48 bits of 1-second windows is > 8.9 million years).
        let window = (now_ms / window_ms) & 0x0000_FFFF_FFFF_FFFF;
        let mut cur = self.state.load(Ordering::Relaxed);
        loop {
            let cur_window = cur >> 16;
            let cur_count = (cur & 0xFFFF) as u16;
            let next = if cur == u64::MAX || cur_window != window {
                (window << 16) | 1
            } else if cur_count < self.burst {
                (window << 16) | u64::from(cur_count + 1)
            } else {
                self.suppressed.fetch_add(1, Ordering::Relaxed);
                return None;
            };
            match self.state.compare_exchange_weak(
                cur,
                next,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Some(self.suppressed.swap(0, Ordering::AcqRel)),
                Err(actual) => cur = actual,
            }
        }
    }

    /// Current count of suppressed events waiting to be reported.
    #[cfg(test)]
    pub(crate) fn suppressed_count(&self) -> u64 {
        self.suppressed.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn parse_thread_veh_low01_opt_env_defaults_on_and_respects_zero() {
        assert!(parse_thread_veh_low01_opt_env(None));
        assert!(parse_thread_veh_low01_opt_env(Some(&OsString::from("1"))));
        assert!(parse_thread_veh_low01_opt_env(Some(&OsString::from("true"))));
        assert!(!parse_thread_veh_low01_opt_env(Some(&OsString::from("0"))));
    }

    #[test]
    fn parse_win32_hle_low01_opt_env_defaults_on_and_respects_zero() {
        assert!(parse_win32_hle_low01_opt_env(None));
        assert!(parse_win32_hle_low01_opt_env(Some(&OsString::from("1"))));
        assert!(parse_win32_hle_low01_opt_env(Some(&OsString::from("true"))));
        assert!(!parse_win32_hle_low01_opt_env(Some(&OsString::from("0"))));
    }

    #[test]
    fn rate_limiter_allows_burst_suppresses_excess_and_reports_on_next_window() {
        let limiter = LogRateLimiter::new(1000, 3);
        assert_eq!(limiter.try_acquire_at(0), Some(0));
        assert_eq!(limiter.try_acquire_at(10), Some(0));
        assert_eq!(limiter.try_acquire_at(999), Some(0));
        assert_eq!(limiter.try_acquire_at(999), None);
        assert_eq!(limiter.try_acquire_at(999), None);
        assert_eq!(limiter.suppressed_count(), 2);

        // Next window resets burst and reports the 2 suppressed lines.
        assert_eq!(limiter.try_acquire_at(1000), Some(2));
        assert_eq!(limiter.suppressed_count(), 0);
        assert_eq!(limiter.try_acquire_at(1001), Some(0));
    }

    #[test]
    fn rate_limiter_concurrent_burst_never_exceeds_limit() {
        let limiter = Arc::new(LogRateLimiter::new(1000, 8));
        let allowed = Arc::new(AtomicUsize::new(0));
        let threads = 8;
        let per_thread = 100;
        let mut handles = Vec::with_capacity(threads);
        for _ in 0..threads {
            let limiter = Arc::clone(&limiter);
            let allowed = Arc::clone(&allowed);
            handles.push(std::thread::spawn(move || {
                for _ in 0..per_thread {
                    if limiter.try_acquire_at(500).is_some() {
                        allowed.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let total_allowed = allowed.load(Ordering::Relaxed);
        assert_eq!(total_allowed, 8);
        assert_eq!(
            total_allowed as u64 + limiter.suppressed_count(),
            (threads * per_thread) as u64
        );
    }

    #[test]
    fn protected_telemetry_lines_bypass_rate_limit() {
        assert!(is_protected_telemetry_line("times between presents: p99=12.1ms"));
        assert!(is_protected_telemetry_line("[SPIKE] frame=42 dt=19.4ms"));
        assert!(is_protected_telemetry_line("[HITCH_HLE] frame=42 cpu_ms=12.40"));
        assert!(is_protected_telemetry_line("[monkey] yaw step 3"));
        assert!(is_protected_telemetry_line("[frame_guard] active"));
        assert!(is_protected_telemetry_line("cardzones: 42 MiB"));
        assert!(!is_protected_telemetry_line("normal noisy title warning"));
    }
}
