//! The host's command allocators, shared by the lists a thread records one
//! after another in a frame.
//!
//! D3D12's rules: an allocator backs any number of lists, but only one of
//! them may be recording at a time; it may be reset only once the card
//! runs no list recorded from it; a list may be reset onto any allocator of
//! its type once it is closed, its earlier submission still running or
//! not. Its memory grows with what is recorded and is reused, not given
//! back, at its reset.
//!
//! So an allocator is taken by a thread for the frame (`crate::queue`'s
//! presents) it is taken in, and every list that thread opens in that frame
//! records from it while no other list is recording from it (a second list
//! the thread has open at the same time takes a second allocator). Each
//! list opened on it holds a [`Lease`] until its recording is done with:
//! the list is opened again (its submission has finished by then), given
//! back once its flight has landed, or dropped. When the frame has moved on
//! and every lease is back, the allocator is reset and kept for the next
//! thread that needs one. The lists the card may still run hold their
//! leases, and only those: that is what keeps an allocator from being reset
//! under them, whichever thread recorded, submitted or landed them.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

/// The kinds of allocator: for direct lists (both host queues run them,
/// `crate::queues::COMPUTE_TYPE`) and for the copy queue's.
pub(crate) const DIRECT: usize = 0;
pub(crate) const COPY: usize = 1;
const KINDS: [D3D12_COMMAND_LIST_TYPE; 2] = [D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_LIST_TYPE_COPY];

/// One allocator and what it is used for.
struct Pooled {
    allocator: ID3D12CommandAllocator,
    kind: usize,
    state: Mutex<State>,
}

// SAFETY: D3D12 allocators may be used from any thread; every use of this
// one (a list opened on it, its reset) is claimed under `state` first, so
// two threads never use it at once.
unsafe impl Send for Pooled {}
// SAFETY: as above.
unsafe impl Sync for Pooled {}

#[derive(Default)]
struct State {
    /// Leases out: lists recorded from it since its reset whose recording
    /// is not done with.
    leases: u32,
    /// One of those lists is recording.
    recording: bool,
    /// In a thread's allocators for the frame ([`Taken`]): lists may still
    /// be opened on it.
    taken: bool,
    /// The last frame a list was opened on it, for the counts.
    frame: u64,
}

impl Drop for Pooled {
    fn drop(&mut self) {
        COUNTS[ALIVE].fetch_sub(1, Relaxed);
    }
}

/// What a list holds of the allocator it was opened on, until its recording
/// is done with: dropped, it gives the allocator back.
pub(crate) struct Lease {
    pooled: Arc<Pooled>,
    /// The list is recording (opened and not closed yet).
    recording: AtomicBool,
}

impl Lease {
    /// The list was closed: the allocator may take another list.
    pub(crate) fn closed(&self) {
        if self.recording.swap(false, Relaxed) {
            lock(&self.pooled).recording = false;
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut state = lock(&self.pooled);
        if *self.recording.get_mut() {
            state.recording = false;
        }
        state.leases -= 1;
        if state.leases == 0 && !state.taken {
            drop(state);
            free(self.pooled.clone());
        }
    }
}

fn lock(pooled: &Pooled) -> std::sync::MutexGuard<'_, State> {
    pooled.state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Allocators reset, with no list recorded from them, by kind.
static FREE: Mutex<[Vec<Arc<Pooled>>; 2]> = Mutex::new([Vec::new(), Vec::new()]);

/// Whether finished command allocators offload `Reset()` onto a lightweight
/// background thread (`LARP_ALLOC_RESET_OFFLOAD_OPT`, default ON; `=0` opt-out).
#[inline]
const fn alloc_reset_offload_opt_enabled() -> bool {
    true
}

const RESET_QUEUE_CAP: usize = 256;
const RESERVE: [usize; 2] = [16, 4];

#[derive(Default)]
struct ResetWork {
    pending: VecDeque<Arc<Pooled>>,
    refill: [bool; 2],
}

struct ResetOffload {
    queue: Mutex<ResetWork>,
    wake: Condvar,
}

static RESET_OFFLOAD: OnceLock<Option<&'static ResetOffload>> = OnceLock::new();

fn reset_offload() -> Option<&'static ResetOffload> {
    if !alloc_reset_offload_opt_enabled() {
        return None;
    }
    *RESET_OFFLOAD.get_or_init(|| {
        let state: &'static ResetOffload = Box::leak(Box::new(ResetOffload {
            queue: Mutex::new(ResetWork { pending: VecDeque::with_capacity(64), ..ResetWork::default() }),
            wake: Condvar::new(),
        }));
        match std::thread::Builder::new()
            .name("larp-alloc-reset".into())
            .spawn(move || {
                loop {
                    let work = {
                        let mut q = state.queue.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if let Some(p) = q.pending.pop_front() {
                                break Ok(p);
                            }
                            if let Some(kind) = q.refill.iter().position(|&need| need) {
                                q.refill[kind] = false;
                                break Err(kind);
                            }
                            q = state.wake.wait(q).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    match work {
                        Ok(pooled) => free_inline(pooled),
                        Err(kind) => refill(kind),
                    }
                }
            }) {
            Ok(_) => Some(state),
            Err(e) => {
                tracing::warn!(error = %e, "allocators: failed to spawn larp-alloc-reset; falling back to inline reset");
                None
            }
        }
    })
}

fn free_inline(pooled: Arc<Pooled>) {
    let _zone = larp_tracy::zone!("allocator: reset retired allocator");
    // SAFETY: every list recorded from it since its reset gave its lease
    // back: none is recording, and none the card may still run.
    if let Err(e) = unsafe { pooled.allocator.Reset() } {
        crate::host::fail(format_args!("a command allocator did not reset ({e})"));
    }
    COUNTS[RESET].fetch_add(1, Relaxed);
    let kind = pooled.kind;
    FREE.lock().unwrap_or_else(|e| e.into_inner())[kind].push(pooled);
}

/// Keeps these allocators ready before a recording or copy burst asks for
/// them. A full pool needs no device call, and retired leases get priority.
fn refill(kind: usize) {
    for _ in 0..RESERVE[kind] {
        if FREE.lock().unwrap_or_else(|e| e.into_inner())[kind].len() >= RESERVE[kind] {
            return;
        }
        let Ok(pooled) = make(kind) else { return };
        let mut free = FREE.lock().unwrap_or_else(|e| e.into_inner());
        free[kind].push(pooled);
    }
}

/// Resets an allocator no lease and no thread holds and keeps it for reuse.
/// (Nothing else can reach it: no thread takes it, no list is on it.)
fn free(pooled: Arc<Pooled>) {
    if let Some(offload) = reset_offload() {
        let mut q = {
            let _zone = larp_tracy::zone!("allocator: wait for retired queue");
            offload.queue.lock().unwrap_or_else(|e| e.into_inner())
        };
        if q.pending.len() < RESET_QUEUE_CAP {
            let was_empty = q.pending.is_empty();
            q.pending.push_back(pooled);
            drop(q);
            if was_empty {
                offload.wake.notify_one();
            }
            return;
        }
    }
    free_inline(pooled);
}

/// A thread's allocators for the frame, by kind.
struct Taken {
    frame: u64,
    by_kind: [Vec<Arc<Pooled>>; 2],
}

impl Taken {
    /// The frame moved on (or the thread ends): its allocators take no
    /// more lists, and those with no lease out are reset.
    fn let_go(&mut self) {
        for pooled in self.by_kind.iter_mut().flat_map(|allocators| allocators.drain(..)) {
            let mut state = lock(&pooled);
            state.taken = false;
            if state.leases == 0 {
                drop(state);
                free(pooled);
            }
        }
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        self.let_go();
    }
}

thread_local! {
    static TAKEN: RefCell<Taken> = const { RefCell::new(Taken { frame: 0, by_kind: [Vec::new(), Vec::new()] }) };
}

/// Opens a list on an allocator of `kind` of this thread's (`with` resets a
/// list onto it, or makes one on it): the lease it holds, and what `with`
/// gave.
fn open_with<T>(
    kind: usize,
    with: impl FnOnce(&ID3D12CommandAllocator) -> windows::core::Result<T>,
) -> windows::core::Result<(Lease, T)> {
    let frame = crate::queue::presented();
    let pooled = TAKEN
        .try_with(|taken| -> windows::core::Result<Arc<Pooled>> {
            let mut taken = taken.borrow_mut();
            if taken.frame != frame {
                taken.let_go();
                taken.frame = frame;
            }
            let found = taken.by_kind[kind].iter().find(|p| claim(p, frame)).cloned();
            match found {
                Some(p) => Ok(p),
                None => {
                    let p = take(kind, true)?;
                    claim(&p, frame);
                    taken.by_kind[kind].push(p.clone());
                    Ok(p)
                }
            }
        })
        .unwrap_or_else(|_| {
            // The thread is ending: one allocator for this list alone.
            let p = take(kind, false)?;
            claim(&p, frame);
            Ok(p)
        })?;
    let lease = Lease { pooled, recording: AtomicBool::new(true) };
    COUNTS[LISTS].fetch_add(1, Relaxed);
    let made = {
        let _zone = larp_tracy::zone!("allocator: D3D12 list reset or creation");
        with(&lease.pooled.allocator)?
    };
    Ok((lease, made))
}

/// Claims `pooled` for a list to record on, if none is recording on it.
fn claim(pooled: &Pooled, frame: u64) -> bool {
    let mut state = lock(pooled);
    if state.recording {
        return false;
    }
    state.recording = true;
    state.leases += 1;
    if state.frame != frame {
        state.frame = frame;
        COUNTS[USED].fetch_add(1, Relaxed);
    }
    true
}

/// A reset allocator of `kind`, kept or made, taken by a thread (`taken`)
/// or by one list alone.
fn take(kind: usize, taken: bool) -> windows::core::Result<Arc<Pooled>> {
    let _zone = larp_tracy::zone!("allocator: take from pool");
    static RESERVE_ON: OnceLock<bool> = OnceLock::new();
    let reserve = *RESERVE_ON.get_or_init(|| std::env::var_os("LARP_ALLOC_RESERVE").is_some_and(|value| value == "1"));
    let (mut kept, available) = {
        let mut free = FREE.lock().unwrap_or_else(|e| e.into_inner());
        let pool = &mut free[kind];
        (pool.pop(), pool.len())
    };
    if (kept.is_none() || (reserve && available < RESERVE[kind])) && let Some(offload) = reset_offload() {
        let pending = {
            let mut q = offload.queue.lock().unwrap_or_else(|e| e.into_inner());
            if reserve && !q.refill[kind] {
                q.refill[kind] = true;
                offload.wake.notify_one();
            }
            if kept.is_none() {
                q.pending.iter().position(|p| p.kind == kind).and_then(|i| q.pending.remove(i))
            } else {
                None
            }
        };
        if let Some(p) = pending {
            let _zone = larp_tracy::zone!("allocator: reset pending allocator inline");
            // SAFETY: popped from reset queue; no lease or thread holds it.
            if let Err(e) = unsafe { p.allocator.Reset() } {
                crate::host::fail(format_args!("a command allocator did not reset ({e})"));
            }
            COUNTS[RESET].fetch_add(1, Relaxed);
            kept = Some(p);
        }
    }
    let pooled = match kept {
        Some(p) => p,
        None => make(kind)?,
    };
    lock(&pooled).taken = taken;
    Ok(pooled)
}

fn make(kind: usize) -> windows::core::Result<Arc<Pooled>> {
    let _zone = larp_tracy::zone!("allocator: create allocator");
    let Some(host) = crate::host::host() else {
        return Err(windows::core::Error::empty());
    };
    crate::made::at(if kind == COPY { "copy command allocator" } else { "command allocator" }, 0);
    // SAFETY: plain object creation.
    let allocator: ID3D12CommandAllocator = unsafe { host.device.CreateCommandAllocator(KINDS[kind]) }?;
    COUNTS[ALIVE].fetch_add(1, Relaxed);
    Ok(Arc::new(Pooled { allocator, kind, state: Mutex::default() }))
}

/// Opens the closed list `list`, of `kind`, for recording on one of this
/// thread's allocators: the lease it holds until its recording is done
/// with. The list's earlier submission need not have finished.
pub(crate) fn open(kind: usize, list: &ID3D12GraphicsCommandList) -> windows::core::Result<Lease> {
    // SAFETY: a closed list of ours, onto an allocator of its type no other
    // list is recording on.
    open_with(kind, |allocator| unsafe { list.Reset(allocator, None) }).map(|(lease, ())| lease)
}

/// A new list of `kind`, open for recording on one of this thread's
/// allocators, and its lease.
pub(crate) fn create(kind: usize, device: &ID3D12Device) -> windows::core::Result<(Lease, ID3D12GraphicsCommandList)> {
    // SAFETY: plain object creation, on an allocator of its type no other
    // list is recording on.
    open_with(kind, |allocator| unsafe { device.CreateCommandList(0, KINDS[kind], allocator, None) })
}

/// A new list of `kind`, closed, on no allocator ([`open`] opens it).
pub(crate) fn closed_list(kind: usize, device: &ID3D12Device) -> windows::core::Result<ID3D12GraphicsCommandList> {
    use windows::core::Interface;
    // SAFETY: plain object creation.
    unsafe { device.cast::<ID3D12Device4>()?.CreateCommandList1(0, KINDS[kind], D3D12_COMMAND_LIST_FLAG_NONE) }
}

const USED: usize = 0;
const RESET: usize = 1;
const LISTS: usize = 2;
const SKIPPED: usize = 3;
const ALIVE: usize = 4;
/// Since the last report: allocators a list was opened on in a frame
/// (counted once a frame each), allocator resets, lists opened on them,
/// host lists a submission did not send as they held nothing
/// ([`skipped`]); and allocators alive.
static COUNTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// A submission did not send a host list: it was given back with nothing
/// recorded since (a title list submitted again with no reset).
pub(crate) fn skipped() {
    COUNTS[SKIPPED].fetch_add(1, Relaxed);
}

/// Since the last report (diagnostics): host lists sent that hold no work
/// by `crate::host::HostList::untouched` (no draw, dispatch, copy, clear,
/// texture state or bottom-of-pipe write; barriers on no texture and state
/// alone do not count).
#[cfg(feature = "diagnostics")]
static UNTOUCHED: AtomicU64 = AtomicU64::new(0);

/// A host list with no work by that measure was sent (diagnostics).
#[cfg(feature = "diagnostics")]
pub(crate) fn sent_untouched() {
    UNTOUCHED.fetch_add(1, Relaxed);
}

/// The report's line, per frame (every build, beside the host objects
/// made).
pub(crate) fn log(frames: f64) {
    let [used, reset, lists, skipped] = [USED, RESET, LISTS, SKIPPED].map(|i| COUNTS[i].swap(0, Relaxed));
    let free = FREE.lock().unwrap_or_else(|e| e.into_inner()).iter().map(Vec::len).sum::<usize>();
    #[cfg(feature = "diagnostics")]
    let untouched = format!(
        "; host lists sent that hold no work (no draw, dispatch, copy, clear, texture state or bottom-of-pipe write) {:.1}",
        UNTOUCHED.swap(0, Relaxed) as f64 / frames
    );
    #[cfg(not(feature = "diagnostics"))]
    let untouched = "";
    tracing::debug!(
        "command allocators a frame: {:.1} recorded into, {:.1} lists opened on them ({:.1} an allocator), {:.1} reset; \
         {} alive, {free} of them reset and free; host lists not sent as they held nothing {:.1}{untouched}",
        used as f64 / frames,
        lists as f64 / frames,
        lists as f64 / used.max(1) as f64,
        reset as f64 / frames,
        COUNTS[ALIVE].load(Relaxed),
        skipped as f64 / frames,
    );
}
