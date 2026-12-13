#![allow(dead_code)]
//! Single-maker deduplication for `crate::shadow::lookup`: prevents multiple
//! recording threads from simultaneously creating duplicate host copies for the
//! same title buffer range.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

type MakeKey = (u64, u64, usize, bool);

struct Making {
    keys: Mutex<HashMap<MakeKey, u32>>,
    done: Condvar,
}

fn making() -> &'static Making {
    static M: OnceLock<Making> = OnceLock::new();
    M.get_or_init(|| Making {
        keys: Mutex::new(HashMap::new()),
        done: Condvar::new(),
    })
}

thread_local! {
    static MINE: RefCell<Vec<MakeKey>> = const { RefCell::new(Vec::new()) };
}

pub(crate) struct MakerGuard {
    key: MakeKey,
}

impl Drop for MakerGuard {
    fn drop(&mut self) {
        let m = making();
        let mut keys = m.keys.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = keys.get_mut(&self.key) {
            if *n <= 1 {
                keys.remove(&self.key);
            } else {
                *n -= 1;
            }
        }
        drop(keys);
        MINE.with(|v| {
            let mut v = v.borrow_mut();
            if let Some(at) = v.iter().rposition(|k| *k == self.key) {
                v.remove(at);
            }
        });
        m.done.notify_all();
    }
}

pub(crate) enum Turn {
    Make(Option<MakerGuard>),
    Waited,
}

/// A speculative caller can skip a copy already being built. Claiming a
/// new key still uses the same lifetime and publication as a demand maker.
pub(crate) fn try_turn(start: u64, end: u64, object: usize, in_class: bool) -> Option<MakerGuard> {
    let key = (start, end, object, in_class);
    let mut keys = making().keys.try_lock().ok()?;
    if keys.contains_key(&key) {
        return None;
    }
    keys.insert(key, 1);
    drop(keys);
    MINE.with(|v| v.borrow_mut().push(key));
    Some(MakerGuard { key })
}

/// Ensures at most one thread creates a host copy for `(start, end, object, in_class)`
/// at a time; concurrent callers wait up to 200 ms and re-query the shadow table.
pub(crate) fn turn(start: u64, end: u64, object: usize, in_class: bool) -> Turn {
    let key = (start, end, object, in_class);
    if MINE.with(|v| v.borrow().contains(&key)) {
        return Turn::Make(None);
    }
    let m = making();
    let mut keys = m.keys.lock().unwrap_or_else(|e| e.into_inner());
    if keys.contains_key(&key) {
        let _zone = larp_tracy::zone!("title buffer: wait for another maker");
        let began = Instant::now();
        let most = Duration::from_millis(200);
        while keys.contains_key(&key) {
            let left = most.saturating_sub(began.elapsed());
            if left.is_zero() {
                break;
            }
            keys = m.done.wait_timeout(keys, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        if !keys.contains_key(&key) {
            return Turn::Waited;
        }
    }
    *keys.entry(key).or_insert(0) += 1;
    drop(keys);
    MINE.with(|v| v.borrow_mut().push(key));
    Turn::Make(Some(MakerGuard { key }))
}

#[inline(always)]
pub(crate) fn after_wait(_made: bool, _holds: bool) {}

#[inline(always)]
pub(crate) fn copy_lost(_beaten: bool) {}

#[inline(always)]
pub(crate) fn frame() {}

#[inline(always)]
pub(crate) fn report() {}

// Zero-sized no-op stubs (standing copy slabs permanently removed).
pub(crate) struct Slab;

impl Slab {
    #[inline(always)]
    pub(crate) fn card(&self) -> bool { false }
    #[inline(always)]
    pub(crate) fn needs_fill(&self) -> bool { false }
    #[inline(always)]
    pub(crate) fn bytes(&self) -> u64 { 0 }
    #[inline(always)]
    pub(crate) fn resource(&self) -> &ID3D12Resource { unreachable!() }
    #[inline(always)]
    pub(crate) fn data(&self) -> *mut u8 { std::ptr::null_mut() }
}

#[derive(Clone, Copy)]
pub(crate) enum CardKind {
    Taken,
    Owned,
    Uploaded,
}

#[inline(always)]
pub(crate) fn take(_size: u64) -> Option<Slab> { None }
#[inline(always)]
pub(crate) fn give_back(_slab: Slab) {}
#[inline(always)]
pub(crate) fn alive(_size: u64, _up: bool) {}
#[inline(always)]
pub(crate) fn card_counting() -> bool { false }
#[inline(always)]
pub(crate) fn card_not_served(_owned: bool) {}
#[inline(always)]
pub(crate) fn take_card(_size: u64) -> Option<Slab> { None }
#[inline(always)]
pub(crate) fn card_made(_kind: CardKind, _size: u64, _ns: u64) -> bool { false }
#[inline(always)]
pub(crate) fn card_gone(_size: u64) {}
#[inline(always)]
pub(crate) fn card_filled(_bytes: Option<u64>) {}
