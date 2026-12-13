//! Lock only the source pages touched by a snapshot. The old 64-way
//! modulo index serialized all writes behind every 4 MiB copy. Keep that
//! policy for the optional multi-range batch, which takes its own locks.
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::sync::atomic::{AtomicU64, AtomicU32, Ordering::{Acquire, Relaxed, SeqCst}};
use super::{ORDER, ORDER_SHIFT, ORDER_STRIPES};

const SHIFT: u32 = 12;
// The 174 MiB fed heap fits without aliasing. Larger heaps are safe too:
// wrap at the end, taking the lower indices first, at most once each.
const COUNT: usize = 1 << 16;
// For short draw records sharing a page, serialize only common cache
// lines. The active table is fixed at startup. A snapshot may not use
// the legacy mutex and the line mask for the same page on different calls.
#[allow(dead_code)]
pub(super) enum Guard {
    Page(MutexGuard<'static, ()>),
    Lines(&'static Page, u64),
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Guard::Lines(page, mask) = *self {
            let prior = page.busy.fetch_and(!mask, SeqCst);
            debug_assert_eq!(prior & mask, mask);
            // Pair flag/recheck with clear/test. A waiter either observes
            // the clear or registers before our waiter count check.
            if page.waiters.load(SeqCst) != 0 && let Some(&(_, wake)) = crate::fence::address_wait() {
                // SAFETY: the page table remains live for the process.
                unsafe { wake(std::ptr::from_ref(&page.busy).cast()) };
            }
        }
    }
}

// Ranges are inclusive here, so the last bit is always in 0..64.
#[inline]
fn mask(lo: usize, hi: usize) -> u64 {
    (u64::MAX << ((lo >> 6) & 63)) & (u64::MAX >> (63 - ((hi >> 6) & 63)))
}

#[repr(align(64))]
pub(super) struct Page {
    mutex: Mutex<()>,
    busy: AtomicU64,
    waiters: AtomicU32,
}
pub(super) struct Order {
    pages: Box<[Page]>,
    lines: bool,
}

impl Page {
    #[inline]
    fn try_lines(&'static self, mask: u64) -> Option<Guard> {
        let mut prior = self.busy.load(Relaxed);
        while prior & mask == 0 {
            match self.busy.compare_exchange_weak(prior, prior | mask, Acquire, Relaxed) {
                Ok(_) => return Some(Guard::Lines(self, mask)),
                Err(actual) => prior = actual,
            }
        }
        None
    }

    #[cold]
    fn wait(&'static self, mask: u64) -> Guard {
        let _zone = larp_tracy::zone!("lock wait: heap source lines");
        for _ in 0..12 {
            std::hint::spin_loop();
            if let Some(guard) = self.try_lines(mask) {
                return guard;
            }
        }
        self.waiters.fetch_add(1, SeqCst);
        loop {
            let before = self.busy.load(SeqCst);
            if before & mask == 0 {
                if let Some(guard) = self.try_lines(mask) {
                    self.waiters.fetch_sub(1, SeqCst);
                    return guard;
                }
            } else if let Some(&(wait, _)) = crate::fence::address_wait() {
                // SAFETY: aligned eight-byte words, with static storage for
                // the watched atomic. Re-check after every return.
                unsafe { wait(std::ptr::from_ref(&self.busy).cast(), (&raw const before).cast(), size_of::<u64>(), 1) };
            } else {
                std::thread::yield_now();
            }
        }
    }
}

pub(super) fn active() -> Option<&'static Order> {
    static MAP: OnceLock<Option<Order>> = OnceLock::new();
    MAP.get_or_init(|| {
        if super::batch_releases() || std::env::var_os("LARP_HEAP_SOURCE_PAGES").is_some_and(|v| v != "1") {
            return None;
        }
        Some(Order {
            pages: (0..COUNT).map(|_| Page {
                mutex: Mutex::new(()), busy: AtomicU64::new(0), waiters: AtomicU32::new(0),
            }).collect(),
            lines: std::env::var_os("LARP_HEAP_SOURCE_LINES").is_none_or(|v| v == "1"),
        })
    }).as_ref()
}

// The caller holds its publication lane and may not wait on a source.
// A failed try falls through to the unlocked-lane snapshot path.
pub(super) fn try_small(from: usize, to: usize) -> Option<Guard> {
    if let Some(order) = active() {
        let first = from >> SHIFT;
        if first != (to - 1) >> SHIFT {
            return None;
        }
        let page = &order.pages[first % COUNT];
        return if order.lines {
            page.try_lines(mask(from, to - 1))
        } else {
            page.mutex.try_lock().ok().map(Guard::Page)
        };
    }
    let first = from >> ORDER_SHIFT;
    (first == (to - 1) >> ORDER_SHIFT).then(|| ORDER[first % ORDER_STRIPES].try_lock().ok()).flatten().map(Guard::Page)
}

impl Order {
    #[inline]
    fn lock(&'static self, i: usize, bits: u64) -> Guard {
        let page = &self.pages[i];
        if self.lines {
            page.try_lines(bits).unwrap_or_else(|| page.wait(bits))
        } else {
            Guard::Page(crate::lock_zoned!(page.mutex, "lock wait: heap source page"))
        }
    }

    pub(super) fn snapshot<R>(&'static self, src: usize, len: usize, read: impl FnOnce() -> R) -> R {
        let hi = src + (len.max(1) - 1);
        let first = src >> SHIFT;
        let last = hi >> SHIFT;
        let start = first % COUNT;
        let _one;
        let _two;
        let _many;
        match last - first {
            0 => _one = self.lock(start, mask(src, hi)),
            1 => {
                let end = last % COUNT;
                let head = (start, mask(src, usize::MAX));
                let tail = (end, mask(0, hi));
                let (a, b) = if start < end { (head, tail) } else { (tail, head) };
                _one = self.lock(a.0, a.1);
                _two = self.lock(b.0, b.1);
            }
            _ => _many = self.range(start, (last - first + 1).min(COUNT), src, hi),
        }
        read()
    }

    #[inline(never)]
    fn range(&'static self, start: usize, n: usize, src: usize, hi: usize) -> Vec<Guard> {
        let end = start + n;
        let mut guards = Vec::with_capacity(n);
        for i in (0..end.saturating_sub(COUNT)).chain(start..end.min(COUNT)) {
            // A range spanning the entire table may touch its first page
            // twice. Take every bit once instead of reacquiring a page.
            let bits = if n == COUNT {
                u64::MAX
            } else if i == start {
                mask(src, usize::MAX)
            } else if i == (end - 1) % COUNT {
                mask(0, hi)
            } else {
                u64::MAX
            };
            guards.push(self.lock(i, bits));
        }
        guards
    }
}
