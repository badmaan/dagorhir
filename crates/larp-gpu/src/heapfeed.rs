//! The title's graphics heap as one buffer in the card's memory, fed from
//! title memory at the moments the title states a range of it written.
//!
//! Title memory stays what the title reads and writes. The heap's title
//! buffer (the title's resource over its transient pool, frame heaps and
//! pools) gets one buffer in the card's memory, which shaders bind and
//! which is the layer's only copy of it (`crate::shadow`, the fed heap).
//! Its whole range goes up once when it is made ([`fill`]). After that the
//! title-side hooks call [`written`] with each range the title announces:
//! the bytes are taken from title memory into upload memory at once, on the
//! caller's thread, and a copy of them into the card buffer is queued.
//! Ahead of every host submission the copies queued so far go to the copy
//! queue (`crate::host`, `Host::copy_send`), and the submission's queue
//! waits for them (`Host::behind_copies`). Nothing comes back from the card
//! and nothing is compared: the card's own writes live in the card buffer
//! alone, and the ranges the card alone writes (the title's frame heaps 4
//! and 5, [`cards_own`]) are never a copy's destination.
//!
//! The feed knows nothing of the title's structures: the hooks turn the
//! title's calls into byte ranges.
//!
//! The feed's lock protects what the feed holds; upload memory is made with
//! no lock held, since every submission takes the lock, and the range it
//! was made for is worked out again under the lock before it is cut
//! (`Feed`).
//!
//! Diagnostics builds, `LARP_HEAP_CHECK=1`: the feed keeps a model in
//! the PC's memory of every byte it queued, the first fill's included, and
//! at each flip ([`flipped`]) compares title memory with it over the heap's
//! range but the transient pool ([`transient_pool`]), whose pages of
//! contexts still recording differ rightly. A difference is a CPU write no
//! announcement carried; one in the card's own ranges is a CPU write where
//! the design has the CPU write nothing. And at each list's submission
//! ([`Reads`]) it compares title memory with the model over the ranges of
//! the heap the list's binds read, the transient pool's included: a
//! difference there is bytes a list is sent to read that had not gone up
//! as they are, announced after the list or written after their
//! announcement.
//!
//! Such a difference is one of three things, which the submission alone
//! cannot tell apart: bytes the title wrote for the list's frame and
//! announced only after the submission (the card is stale for the list);
//! bytes inside a wide view that no shader of the list reads; bytes the
//! title already wrote for a later frame, or a list submitted late (a part
//! a queue held behind a wait). So each differing range is said with the
//! list's host queue, whether it is a released part, how many frame-heap
//! flips lie between the recording of its binds and its submission, the
//! program whose bind asked and the runs of differing bytes in it (where in
//! a view they lie); and it is followed ([`Follow`]) to the announcements
//! that cover its runs afterwards: which announcement, before the list's
//! flight landed or by which flip, and whether it carried the bytes the
//! list was sent beside, or never within [`FOLLOW_FLIPS`] flips.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use crate::host::{CopyClass, CopyUp};
use crate::shadow::Shadow;
use crate::staging::{Made, Piece, Staging, Want};

mod final_writes;
pub(crate) use final_writes::packed as pack_lane_writes;
mod prestage;
mod stitch;

pub(crate) fn prestage_enabled() -> bool {
    prestage::enabled()
}

/// What the title's announcement was (for the counts only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A cache write-back of cached heap memory.
    WriteBack,
    /// The frame heaps' flip: what was allocated after the write-back job.
    Flip,
    /// A transient page released.
    TransientRelease,
    /// A kept transient page at a kick, up to its cursor.
    TransientKick,
    /// A transient page its context retired and still holds, at the enqueue
    /// of lists that read it.
    TransientRetired,
    /// The material constants pool.
    Material,
    /// The record pool.
    RecordPool,
    /// The instance lists a view's finish job fills (frame heap 5).
    InstanceLists,
    /// A write of the layer's own into title memory ([`layer_wrote`]).
    Layer,
}

#[cfg(feature = "diagnostics")]
impl Event {
    /// The announcement in words, for the check's lines.
    fn words(self) -> &'static str {
        match self {
            Event::WriteBack => "a cache write-back",
            Event::Flip => "the frame heaps' flip",
            Event::TransientRelease => "a transient release",
            Event::TransientKick => "a transient kick",
            Event::TransientRetired => "a retired transient page at an enqueue",
            Event::Material => "the material constants",
            Event::RecordPool => "the record pool",
            Event::InstanceLists => "a view's instance lists",
            Event::Layer => "a write of ours",
        }
    }
}

/// How many [`Event`]s there are.
const EVENTS: usize = 9;

/// Whether the title-side hooks are all in ([`hooked`]).
static HOOKED: AtomicBool = AtomicBool::new(false);

/// Whether the heap is not fed: said once, at the first ask for its title
/// buffer that finds it cannot be ([`feeding`], [`refused`]).
static NOT_FED: AtomicBool = AtomicBool::new(false);

/// The title-side hooks are all in: announcements will come. Without this
/// the heap is not fed.
pub fn hooked() {
    // Create the optional helper before any title lane or range lock.
    let _ = writeback_worker();
    HOOKED.store(true, Ordering::Relaxed);
}

/// Whether the heap is fed here (or is to be, once its title buffer is
/// asked for): otherwise a hook has nothing to tell.
pub fn on() -> bool {
    HOOKED.load(Ordering::Relaxed) && !NOT_FED.load(Ordering::Acquire)
}

/// A title buffer `[start, start + len)` of the graphics heap is asked for
/// a copy (`crate::shadow`): whether the heap is fed. Says once why not.
pub(crate) fn feeding(start: u64, len: u64) -> bool {
    if NOT_FED.load(Ordering::Acquire) {
        return false;
    }
    if made() {
        return true;
    }
    if !HOOKED.load(Ordering::Relaxed) {
        refused(
            start,
            len,
            "the heap events' hooks, the title's statements that a range of the heap is written, are not all in \
             for this build (`apps/larp` `heap_events`)",
        );
        return false;
    }
    if !crate::titleviews::shown(start as usize, len as usize) {
        refused(start, len, "the runtime's views do not show all of its memory");
        return false;
    }
    true
}

/// The heap is not fed from now on, for `why`: each title buffer in it has
/// a host copy of its own, as other title memory (said once).
pub(crate) fn refused(start: u64, len: u64, why: &str) {
    if !NOT_FED.swap(true, Ordering::AcqRel) {
        tracing::warn!("the title's graphics heap {start:#x}+{len:#x} is not fed, its buffers have host copies of their own: {why}");
    }
}

/// Whether the card buffer is made ([`fill`]).
pub(crate) fn made() -> bool {
    RANGE[1].load(Ordering::Acquire) != 0
}

/// A title buffer `[start, start + len)` of the graphics heap that the fed
/// heap does not hold has a host copy of its own beside it (said once: the
/// heap has one title buffer over all of it, and that is what is fed).
pub(crate) fn beside(start: u64, len: u64) {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        tracing::warn!(
            "the title's graphics heap: a title buffer {start:#x}+{len:#x} outside the fed heap's range has a host copy of its own (said once)"
        )
    });
}

/// A named part of the heap's title memory, `[from, to)`, for the check's
/// report ([`regions`]).
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub name: &'static str,
    pub from: usize,
    pub to: usize,
}

/// A copy queued: `len` bytes from `offset` of upload buffer `buffer` (cut
/// from arena `arena`, `crate::staging::Piece`), to offset `at` of the card
/// buffer.
pub(crate) struct Queued {
    pub(crate) buffer: ID3D12Resource,
    pub(crate) offset: u64,
    pub(crate) arena: Option<usize>,
    pub(crate) at: u64,
    pub(crate) len: u64,
    /// Its place among all copies queued, given once its bytes are taken
    /// ([`SEQ`]): copies go to the card in this order.
    pub(crate) seq: u64,
}

/// The order of copies queued by every thread ([`Queued::seq`]).
static SEQ: AtomicU64 = AtomicU64::new(0);

/// A hint for deciding whether to take a second cut during submission.
/// The locked drain still chooses its own cutoff, including for the tail.
pub(crate) fn snapshot_count() -> u64 {
    SEQ.load(Ordering::Relaxed)
}

fn next_seq() -> u64 {
    SEQ.fetch_add(1, Ordering::Relaxed)
}

/// Locks over the heap's bytes by 64 KiB stripe (a stripe's index modulo
/// their count): taking a range's bytes and its [`Queued::seq`] is one step
/// under the locks of every stripe it touches ([`take_ordered`]), so of two
/// threads taking the same bytes the later bytes get the later number, on
/// lanes and the feed's own path alike. Normally innermost. With open
/// lanes the only blocking order is stripe(s) then the publishing lane.
const ORDER_STRIPES: usize = 64;
const ORDER_SHIFT: u32 = 16;
static ORDER: [Mutex<()>; ORDER_STRIPES] = [const { Mutex::new(()) }; ORDER_STRIPES];

/// Only offer large title write-backs. All other snapshots, direct heap
/// writes and diagnostics retain their original single-thread copy.
const WRITEBACK_MIN: usize = 1 << 20;

struct WritebackTail {
    src: usize,
    dst: usize,
    len: usize,
    result: Arc<Mutex<Option<bool>>>,
}

/// The lane, its staging allocation and all ORDER locks must outlive
/// writes by the helper, even if the caller unwinds. None means the offer
/// is still open. Holding this lock claims exclusive access to the tail.
/// Closing an unclaimed offer prevents any later access to its pointers.
struct WritebackJoin(Arc<Mutex<Option<bool>>>);

impl WritebackJoin {
    fn finish(&self) -> Option<bool> {
        let mut result = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let done = *result;
        result.get_or_insert(false);
        done
    }
}

impl Drop for WritebackJoin {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

fn writeback_worker() -> Option<&'static std::sync::mpsc::SyncSender<WritebackTail>> {
    static WORKER: OnceLock<Option<std::sync::mpsc::SyncSender<WritebackTail>>> = OnceLock::new();
    WORKER.get_or_init(|| {
        if cfg!(feature = "diagnostics") || !crate::safecopy::r422_dirty_opt_enabled()
            || !std::env::var_os("LARP_HEAP_WRITEBACK_SPLIT").is_some_and(|v| v == "1")
        {
            return None;
        }
        // Never queue work behind a busy thread. An idle worker sleeps.
        let (send, recv) = std::sync::mpsc::sync_channel::<WritebackTail>(0);
        std::thread::Builder::new().name("larp-writeback".into()).spawn(move || {
            larp_tracy::thread_name("larp-writeback");
            for tail in recv {
                let mut result = tail.result.lock().unwrap_or_else(|e| e.into_inner());
                if result.is_none() {
                    let _zone = larp_tracy::zone!("heap feed: writeback helper");
                    // This copy issues its own store fence before release.
                    *result = Some(crate::safecopy::copy_known_wc(tail.src as *const u8, tail.dst as *mut u8, tail.len));
                }
            }
        }).ok()?;
        Some(send)
    }).as_ref()
}

fn writeback_copy(src: usize, dst: *mut u8, len: usize) {
    debug_assert!(len >= WRITEBACK_MIN);
    let zone = larp_tracy::zone!("heap feed: writeback copy");
    let mut split = false;
    if let Some(send) = writeback_worker() {
        // Cache-line-aligned boundary, no overlapping stores, even with
        // the unaligned head and tail handling in copy_known_wc.
        let middle = len / 2 - ((dst as usize + len / 2) & 63);
        let join = WritebackJoin(Arc::new(Mutex::new(None)));
        let tail = WritebackTail {
            src: src + middle, dst: dst as usize + middle, len: len - middle, result: join.0.clone(),
        };
        if send.try_send(tail).is_ok() {
            let first = crate::safecopy::copy_known_wc(src as *const u8, dst, middle);
            let second = match join.finish() {
                Some(done) => {
                    split = true;
                    done
                }
                // The helper didn't run before the local half finished.
                None => crate::safecopy::copy_known_wc((src + middle) as *const u8, dst.wrapping_add(middle), len - middle),
            };
            if first && second {
                zone.text(format_args!("{len} {split}"));
                return;
            }
            // A fault on either side requires the original whole-range
            // fallback, including zeroing the entire range on failure.
        }
    }
    take(src, dst, len);
    zone.text(format_args!("{len} fallback"));
}

/// [`take`] and [`next_seq`] as one step for the bytes `[src, src + len)`.
fn take_ordered(src: usize, dst: *mut u8, len: usize) -> u64 {
    ordered(src, len, || take(src, dst, len))
}

fn ordered(src: usize, len: usize, read: impl FnOnce()) -> u64 {
    with_ordered(src, len, || {
        read();
        next_seq()
    })
}

fn open_lanes() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("LARP_HEAP_OPEN_LANES").is_none_or(|v| v == "1")
            && !prestage::enabled() && !batch_releases()
    })
}

mod source_order;

fn with_ordered<R>(src: usize, len: usize, read: impl FnOnce() -> R) -> R {
    if let Some(order) = source_order::active() {
        return order.snapshot(src, len, read);
    }
    let first = src >> ORDER_SHIFT;
    let last = (src + len.max(1) - 1) >> ORDER_SHIFT;
    if first == last {
        let _guard = crate::lock_zoned!(ORDER[first % ORDER_STRIPES], "lock wait: heap source stripe");
        return read();
    }
    let mut on = [false; ORDER_STRIPES];
    for s in first..=last.min(first + ORDER_STRIPES - 1) {
        on[s % ORDER_STRIPES] = true;
    }
    // In index order, so two ranges never wait on each other's stripes.
    let mut guards: [Option<std::sync::MutexGuard<'static, ()>>; ORDER_STRIPES] = std::array::from_fn(|_| None);
    for (i, lock) in ORDER.iter().enumerate() {
        if on[i] {
            guards[i] = Some(crate::lock_zoned!(lock, "lock wait: heap source range"));
        }
    }
    read()
}

/// A thread's own upload memory and the copies it queued, so that
/// announcements on different threads do not wait for one another: only
/// the submission that takes the copies ([`drain_lanes`]) and a trim look
/// at another thread's lane. Copies keep one order across lanes by
/// [`Queued::seq`].
struct Lane {
    staging: Staging,
    small: prestage::Pending,
    queued: Vec<Queued>,
    /// [`OWN`] as last taken, by [`OWN_GEN`].
    own_gen: u64,
    own: Arc<Vec<(usize, usize)>>,
}

/// Every thread's lane, for the submissions that drain them.
static LANES: Mutex<Vec<Arc<Mutex<Lane>>>> = Mutex::new(Vec::new());

/// The card's own ranges ([`cards_own`]) for the lanes, and how often they
/// changed.
static OWN: Mutex<Option<Arc<Vec<(usize, usize)>>>> = Mutex::new(None);
static OWN_GEN: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static LANE: Arc<Mutex<Lane>> = {
        let lane = Arc::new(Mutex::new(Lane {
            staging: Staging::new("upload memory of the fed graphics heap", uploads_made),
            queued: Vec::new(),
            small: prestage::Pending::default(),
            own_gen: u64::MAX,
            own: Arc::new(Vec::new()),
        }));
        LANES.lock().unwrap_or_else(|e| e.into_inner()).push(lane.clone());
        lane
    };
}

/// Whether announcements go through the lanes: always, but for the
/// diagnostics check, which keeps its model under the feed's lock.
fn lanes_on() -> bool {
    #[cfg(feature = "diagnostics")]
    if check_on() {
        return false;
    }
    true
}

/// The first piece of `[at, to)` at or after `at` outside `own` (sorted and
/// apart).
fn next_piece(own: &[(usize, usize)], mut at: usize, to: usize) -> Option<(usize, usize)> {
    let mut i = own.partition_point(|&(_, b)| b <= at);
    while at < to {
        match own.get(i) {
            Some(&(a, b)) if a <= at => {
                at = at.max(b);
                i += 1;
            }
            Some(&(a, _)) => return Some((at, a.min(to))),
            None => return Some((at, to)),
        }
    }
    None
}

/// [`written`] through this thread's lane: `[from, to)` lies in the heap,
/// which starts at `start`. False if the lane is gone (the thread is
/// ending): the caller goes the feed's way.
fn written_lane(from: usize, to: usize, start: usize, event: Event) -> bool {
    LANE.try_with(|lane| {
        let mut at = from;
        let mut made: Option<Made> = None;
        let mut cached_want = false;
        loop {
            let mut l = lane.lock().unwrap_or_else(|e| e.into_inner());
            let own_gen = OWN_GEN.load(Ordering::Acquire);
            if l.own_gen != own_gen {
                l.own = OWN.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
                l.own_gen = own_gen;
            }
            let mut want = None;
            let (mut kept, began) = (0usize, at);
            let mut stopped = to;
            while let Some((a, b)) = next_piece(&l.own, at, to) {
                let Lane { staging, small, .. } = &mut *l;
                // A retry may have been made for a standalone large write
                // whose range changed while we dropped the lane lock.
                let cached = prestage::enabled() && small.accepts(b - a) && (made.is_none() || cached_want);
                let result = if cached {
                    small.snapshot(a, b, start, staging, &mut made)
                } else {
                    let len = b - a;
                    match staging.cut_from(len as u64, &mut made) {
                        Err(w) => Err(w),
                        Ok(Piece { buffer, offset, data, arena }) => {
                            let read = || {
                                if event == Event::WriteBack && len >= WRITEBACK_MIN {
                                    writeback_copy(a, data, len);
                                } else {
                                    take(a, data, len);
                                }
                            };
                            let item = |seq| Queued { buffer, offset, arena, at: (a - start) as u64, len: len as u64, seq };
                            if !open_lanes() {
                                let seq = ordered(a, len, read);
                                l.queued.push(item(seq));
                            } else if len <= 4096 && let Some(_stripe) = source_order::try_small(a, b)
                            {
                                // No blocking acquire in reverse order. Small, uncontended
                                // copies can keep their existing lane guard.
                                read();
                                l.queued.push(item(next_seq()));
                            } else {
                                // cut_from pins a disjoint allocation until taken(). No
                                // other producer writes this thread's lane. A drain can
                                // consume all earlier copies during the wait and memcpy.
                                drop(l);
                                l = with_ordered(a, len, || {
                                    read();
                                    let mut guard = crate::lock_zoned!(lane, "lock wait: heap publish");
                                    // Sequence assignment and insertion stay atomic to
                                    // drain_lanes, and same-byte readers still serialize.
                                    guard.queued.push(item(next_seq()));
                                    guard
                                });
                            }
                            Ok(())
                        }
                    }
                };
                if let Err(w) = result {
                    cached_want = cached;
                    want = Some(w);
                    stopped = a;
                    at = a;
                    break;
                }
                kept += b - a;
                count(2 * event as usize, 1);
                count(2 * event as usize + 1, (b - a) as u64);
                at = b;
            }
            if kept > 0 {
                QUEUED.store(true, Ordering::Release);
            }
            drop(l);
            if kept < stopped - began {
                count(REFUSED, 1);
                count(REFUSED + 1, (stopped - began - kept) as u64);
            }
            // Made for a range that came out otherwise: dropped unlocked.
            drop(made.take());
            let Some(want) = want else { return };
            match want.make_fed() {
                Some(m) => made = Some(m),
                None => {
                    no_upload_memory();
                    return;
                }
            }
        }
    })
    .is_ok()
}

/// Every lane's queued copies into `out`, each piece taken by submission
/// `number` in its lane's upload memory. Under the feed's lock (lock order:
/// the feed, then a lane).
fn drain_lanes(out: &mut Vec<Queued>, number: u64, mut batch: Option<&mut prestage::Batch>) -> bool {
    // One cut for every lane: the copies numbered before it, all of which
    // are in their lanes by the time a lane's lock is had (a number is
    // taken and its copy queued in one hold of the lane's lock). A copy
    // numbered after it stays for the next submission, so no copy goes to
    // the card behind a later-numbered one of the same bytes.
    let cut = SEQ.load(Ordering::Acquire);
    let lanes = LANES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut any = false;
    let mut left = false;
    for lane in &lanes {
        let mut l = crate::lock_zoned!(lane, "lock wait: heap drain lane");
        if let Some(batch) = batch.as_deref_mut() {
            let Lane { small, staging, .. } = &mut *l;
            left |= small.drain(cut, number, staging, batch);
        }
        if l.queued.is_empty() {
            continue;
        }
        // A lane appends sequence numbers under its own lock, so the
        // submission takes a prefix and leaves later copies in place.
        if lane_pieces_enabled() && batch.is_none() && !prestage::enabled()
            && !open_lanes() && !lane.is_poisoned()
            && l.queued.last().is_some_and(|q| q.seq < cut)
        {
            // Without cached snapshots every cut in this lane belongs
            // to a queued piece. While holding its lock, drain them
            // together, leaving the allocation for the next writes.
            out.append(&mut l.queued);
            l.staging.take_all(number);
            any = true;
            continue;
        }
        let ready = l.queued.partition_point(|q| q.seq < cut);
        left |= ready < l.queued.len();
        if ready == 0 {
            continue;
        }
        let start = out.len();
        out.extend(l.queued.drain(..ready));
        for q in &out[start..] {
            l.staging.taken(q.arena, number);
        }
        any = true;
    }
    if left {
        QUEUED.store(true, Ordering::Release);
    }
    any
}

/// The card buffer and what it is of.
struct Heap {
    /// Title memory `[start, end)`: the heap's title buffer.
    start: usize,
    end: usize,
    /// Its copy, the fed heap (`Shadow::fed`), which holds the card buffer.
    shadow: Arc<Shadow>,
}

/// First byte of the mapped card heap. Held for the run by `Feed::heap`.
#[derive(Clone, Copy)]
pub(crate) struct Direct(*mut u8);

// SAFETY: the feed serializes the mapped buffer's CPU writes.
unsafe impl Send for Direct {}

impl Direct {
    pub(crate) fn new(data: *mut u8) -> Self {
        Self(data)
    }
}

/// What the feed holds, under one lock: an announcement takes its bytes and
/// queues its copy under it, so the copies are queued in the order the
/// bytes were taken, whatever threads announce.
///
/// The lock protects what the feed holds; the host's calls that make memory
/// (upload memory, `crate::staging`) are made with no lock held, since every
/// submission takes this lock ([`send`]). Where a range needs upload memory
/// not yet made, the announcement lets the lock go, has it made, takes the
/// lock again and goes on from that range ([`written`], [`fill`]).
struct Feed {
    heap: Option<Heap>,
    direct: Option<Direct>,
    queued: Vec<Queued>,
    staging: Staging,
    /// The ranges the card alone writes, `[from, to)`, sorted and apart
    /// ([`cards_own`]).
    cards_own: Vec<(usize, usize)>,
    /// Disjoint title ranges currently being copied into staging memory
    /// outside the `FEED` mutex (`LARP_HEAPFEED_OPT=1`). Overlapping writers
    /// and `take_for_send`/`send` wait on `IN_FLIGHT_DONE` to preserve strict
    /// ordering.
    in_flight: Vec<(usize, usize)>,
    /// The heap's named parts ([`regions`]), for the check's report.
    #[cfg(feature = "diagnostics")]
    regions: Vec<Region>,
    /// With the check ([`check_on`]): the heap's bytes as the feed queued
    /// them, from the heap's start.
    #[cfg(feature = "diagnostics")]
    model: Option<Vec<u8>>,
    /// With the check: the differing ranges of lists' reads being followed
    /// to the announcements that cover them.
    #[cfg(feature = "diagnostics")]
    follow: Follow,
}

static FEED: Mutex<Feed> = Mutex::new(Feed {
    heap: None,
    direct: None,
    queued: Vec::new(),
    staging: Staging::new("upload memory of the fed graphics heap", uploads_made),
    cards_own: Vec::new(),
    in_flight: Vec::new(),
    #[cfg(feature = "diagnostics")]
    regions: Vec::new(),
    #[cfg(feature = "diagnostics")]
    model: None,
    #[cfg(feature = "diagnostics")]
    follow: Follow::new(),
});

static IN_FLIGHT_DONE: std::sync::Condvar = std::sync::Condvar::new();

#[inline]
const fn heapfeed_opt_enabled() -> bool {
    true
}

/// Minimum byte length to release `FEED` during WC staging memcpy.
const UNLOCKED_COPY_MIN_BYTES: usize = 4096;

#[inline]
fn overlaps_in_flight(in_flight: &[(usize, usize)], from: usize, to: usize) -> bool {
    in_flight.iter().any(|&(a, b)| a < to && b > from)
}

#[inline]
fn remove_in_flight(in_flight: &mut Vec<(usize, usize)>, from: usize, to: usize) {
    if let Some(pos) = in_flight.iter().position(|&r| r == (from, to)) {
        in_flight.swap_remove(pos);
    }
}

/// The transient pool's title range `[from, to)` ([`transient_pool`]).
static TRANSIENT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The title's transient pool is `[range.0, range.1)` of title memory: the
/// check leaves it out ([`flipped`]).
pub fn transient_pool(range: (usize, usize)) {
    TRANSIENT[0].store(range.0 as u64, Ordering::Relaxed);
    TRANSIENT[1].store(range.1 as u64, Ordering::Relaxed);
}

/// `LARP_HEAP_CHECK=1` (diagnostics builds): the check of what went up
/// against title memory, at each flip and at each list's submission.
#[cfg(feature = "diagnostics")]
pub(crate) fn check_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_HEAP_CHECK").is_some_and(|v| v == "1"))
}

fn feed() -> std::sync::MutexGuard<'static, Feed> {
    crate::lock_zoned!(FEED, "lock wait: heap feed")
}

pub(crate) fn trim_uploads(finished: u64, now: u64) {
    let lanes = LANES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for lane in &lanes {
        let released = match lane.try_lock() {
            Ok(mut l) => l.staging.trim(finished, now),
            Err(_) => continue,
        };
        drop(released);
    }
    let released = match FEED.try_lock() {
        Ok(mut feed) => feed.staging.trim(finished, now),
        Err(_) => return,
    };
    if !released.is_empty() {
        tracing::debug!(arenas = released.len(), "fed graphics heap: released idle upload arenas");
    }
}

/// The heap's title range `[start, end)` once its card buffer is made (0, 0
/// before): asked with no lock. Set once, under the feed's lock.
static RANGE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Whether copies are queued (asked at every submission).
static QUEUED: AtomicBool = AtomicBool::new(false);

/// Since the last frame line: per [`Event`], copies queued and their bytes;
/// then ranges refused (in the card's own memory) and their bytes; ranges
/// dropped before the card buffer was made and their bytes; reads of title
/// memory that faulted and went through the kernel; microseconds the
/// feed's lock was held by announcements.
static COUNTS: [AtomicU64; 2 * EVENTS + 6] = [const { AtomicU64::new(0) }; 2 * EVENTS + 6];
const REFUSED: usize = 2 * EVENTS;
const DROPPED: usize = 2 * EVENTS + 2;
const FAULTED: usize = 2 * EVENTS + 4;
const HELD_US: usize = 2 * EVENTS + 5;


/// Whether Wave-3 clear/batch optimizations are enabled
/// (`LARP_CLEAR_BATCH_OPT=1`, default ON; set `0` for A/B comparison).
#[inline]
pub const fn clear_batch_opt_enabled() -> bool {
    true
}

#[inline]
fn count(at: usize, n: u64) {
    if clear_batch_opt_enabled() && !tracing::enabled!(tracing::Level::DEBUG) {
        return;
    }
    COUNTS[at].fetch_add(n, Ordering::Relaxed);
}

/// Upload buffers made for the feed since the start: arenas, buffers of
/// their own; and their bytes.
static MADE: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// [`Staging`]'s note of an upload buffer made.
fn uploads_made(arena: bool, bytes: u64) {
    let i = usize::from(!arena);
    MADE[i].fetch_add(1, Ordering::Relaxed);
    MADE[2 + i].fetch_add(bytes, Ordering::Relaxed);
}

/// Copies `len` bytes of title memory at `src` into `dst` (upload memory
/// of ours). The source lies in the heap's range, which the runtime's views
/// showed whole when the card buffer was made and which stays reserved for
/// the run, so it is read where it is; a fault all the same goes to the
/// kernel's read, and a range the kernel cannot read either is zeros.
fn take(src: usize, dst: *mut u8, len: usize) {
    let ok = if crate::safecopy::r422_dirty_opt_enabled() {
        crate::safecopy::copy_known_wc(src as *const u8, dst, len)
    } else {
        crate::safecopy::copy_known(src as *const u8, dst, len)
    };
    if ok {
        return;
    }
    count(FAULTED, 1);
    // SAFETY: `dst` is mapped upload memory of `len` bytes, written only
    // by this thread under the feed's lock.
    let into = unsafe { std::slice::from_raw_parts_mut(dst, len) };
    if !crate::host::read_title(src as *const u8, into) {
        into.fill(0);
    }
}

impl Feed {
    fn write_direct(&mut self, base: Direct, start: usize, from: usize, to: usize) {
        // SAFETY: the published heap includes the whole translated range.
        let dst = unsafe { base.0.add(from - start) };
        #[cfg(feature = "diagnostics")]
        if let Some(model) = &mut self.model {
            let beside = &mut model[from - start..to - start];
            take(from, beside.as_mut_ptr(), to - from);
            // SAFETY: the source is a separate diagnostic buffer.
            unsafe { std::ptr::copy_nonoverlapping(beside.as_ptr(), dst, to - from) };
        } else {
            take(from, dst, to - from);
        }
        #[cfg(not(feature = "diagnostics"))]
        take(from, dst, to - from);
    }

    /// Title bytes `[from, to)` of the heap into upload memory, and their
    /// copy queued, in this one section of the feed's lock. `made`: upload
    /// memory made for this range's [`Want`] with the lock let go, taken
    /// first; what of it is not used stays there for the caller to drop
    /// with the lock let go. `Err`: the range needs upload memory not yet
    /// made, and nothing was taken or queued.
    fn queue(&mut self, start: usize, from: usize, to: usize, made: &mut Option<Made>) -> Result<(), Want> {
        let len = (to - from) as u64;
        let Piece { buffer, offset, data, arena } = self.staging.cut_from(len, made)?;
        // With the check: taken into the model, and from there into the
        // upload memory (write-combined: not read back).
        #[cfg(feature = "diagnostics")]
        if let Some(model) = &mut self.model {
            let beside = &mut model[from - start..to - start];
            let seq = take_ordered(from, beside.as_mut_ptr(), to - from);
            // SAFETY: `data` is mapped upload memory of `to - from` bytes,
            // apart from the model.
            unsafe { std::ptr::copy_nonoverlapping(beside.as_ptr(), data, to - from) };
            self.queued.push(Queued { buffer, offset, arena, at: (from - start) as u64, len, seq });
            QUEUED.store(true, Ordering::Release);
            return Ok(());
        }
        let seq = take_ordered(from, data, to - from);
        self.queued.push(Queued { buffer, offset, arena, at: (from - start) as u64, len, seq });
        QUEUED.store(true, Ordering::Release);
        Ok(())
    }
}

/// No upload memory could be made for a range of the heap: it did not go
/// up (said once).
fn no_upload_memory() {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| tracing::warn!("the fed graphics heap: no upload memory; a range did not go up (said once)"));
}

/// The fed heap `shadow` (`Shadow::fed`) is made: it is registered, and its
/// whole range goes up from title memory, under the feed's lock (an
/// announcement is then either before it, and inside it, or after it, and
/// queued). Its upload memory is made first with no lock held
/// ([`Feed`]); the lock is then taken again, and if another fill came first
/// what was made is dropped with the lock let go. False if no upload memory
/// could be had for it (the heap is then not fed), or if another fill came
/// first.
pub(crate) fn fill(shadow: &Arc<Shadow>, direct: Option<Direct>) -> bool {
    let (start, len) = shadow.span();
    let (start, end) = (start as usize, (start + len) as usize);
    let mut made: Option<Made> = None;
    loop {
        let mut feed = feed();
        if feed.heap.is_some() {
            drop(feed);
            drop(made);
            return false;
        }
        #[cfg(feature = "diagnostics")]
        if check_on() {
            feed.model = Some(vec![0; end - start]);
        }
        let filled = if let Some(base) = direct {
            feed.write_direct(base, start, start, end);
            finish_direct_writes();
            feed.direct = Some(base);
            Ok(())
        } else {
            feed.queue(start, start, end, &mut made)
        };
        if let Err(want) = filled {
            #[cfg(feature = "diagnostics")]
            {
                feed.model = None;
            }
            drop(feed);
            drop(made.take());
            match want.make_fed() {
                Some(m) => {
                    made = Some(m);
                    continue;
                }
                None => {
                    no_upload_memory();
                    return false;
                }
            }
        }
        #[cfg(feature = "diagnostics")]
        if check_on() {
            tracing::debug!(
                "the fed graphics heap's check (LARP_HEAP_CHECK=1): title memory against what went up, at each flip and at \
                 each list's submission over the ranges its binds read"
            );
        }
        feed.heap = Some(Heap { start, end, shadow: shadow.clone() });
        // (Before the range: a caller that finds the range finds the copy.)
        let _ = FED.set(shadow.clone());
        DIRECT.store(direct.is_some(), Ordering::Release);
        RANGE[0].store(start as u64, Ordering::Release);
        RANGE[1].store(end as u64, Ordering::Release);
        drop(feed);
        drop(made);
        tracing::info!(
            "the title's graphics heap {start:#x}+{len:#x}: one buffer in the card's memory, fed from title memory at the \
             title's announcements {}; nothing compared, nothing fetched back, no guards",
            if direct.is_some() { "through direct card writes" }
            else if crate::host::fed_ordered_active() { "through ordered graphics uploads" }
            else { "through the copy queue" }
        );
        return true;
    }
}

/// The fed heap, if it holds title memory `[start, start + len)`: another
/// title buffer inside the heap's shares its copy.
pub(crate) fn holding(start: u64, len: u64) -> Option<Arc<Shadow>> {
    if crate::copyback::low01_opt_enabled() {
        return copy_holding(start, len).cloned();
    }
    holds(start, len).then(|| feed().heap.as_ref().map(|h| h.shadow.clone())).flatten()
}

/// Whether title memory `[at, at + len)` lies in the fed heap (two loads).
pub(crate) fn holds(at: u64, len: u64) -> bool {
    let end = RANGE[1].load(Ordering::Acquire);
    end != 0 && at >= RANGE[0].load(Ordering::Acquire) && at.saturating_add(len) <= end
}

/// Only ordinary title memory backed by a separate card buffer. The
/// upload path has its own snapshot and store fences. Never skip a cache
/// write-back on CPU-visible card memory or outside the published range.
pub fn staged_source(address: usize, len: usize) -> bool {
    len != 0 && holds(address as u64, len as u64) && !DIRECT.load(Ordering::Acquire)
}

/// The fed heap's copy once its card buffer is made, with no lock: it is
/// made once and never let go (the feed holds it for the run), so what
/// is made on its buffer or answers with it needs no count of its own.
static FED: OnceLock<Arc<Shadow>> = OnceLock::new();

/// [`FED`], if title memory `[at, at + len)` lies in the fed heap.
pub(crate) fn copy_holding(at: u64, len: u64) -> Option<&'static Arc<Shadow>> {
    if !holds(at, len) {
        return None;
    }
    FED.get()
}

/// The card buffer, with the title range it is of (start, bytes), once it
/// is made.
pub(crate) fn card_buffer() -> Option<(ID3D12Resource, u64, u64)> {
    if crate::copyback::low01_opt_enabled() {
        let end = RANGE[1].load(Ordering::Acquire);
        if end == 0 {
            return None;
        }
        let start = RANGE[0].load(Ordering::Acquire);
        let shadow = FED.get()?;
        return Some((shadow.buffer.clone(), start, end.saturating_sub(start)));
    }
    let feed = feed();
    let heap = feed.heap.as_ref()?;
    Some((heap.shadow.buffer.clone(), heap.start as u64, (heap.end - heap.start) as u64))
}

/// `[from, to)` without the ranges in `skip` (sorted and apart), in order.
fn outside(from: usize, to: usize, skip: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = from;
    for &(a, b) in skip.iter().filter(|&&(a, b)| a < to && b > from) {
        if a > at {
            out.push((at, a));
        }
        at = at.max(b);
    }
    if at < to {
        out.push((at, to));
    }
    out
}

static DIRECT: AtomicBool = AtomicBool::new(false);

fn finish_direct_writes() {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: x86-64 supports SFENCE.
    unsafe { std::arch::x86_64::_mm_sfence() };
    #[cfg(not(target_arch = "x86_64"))]
    std::sync::atomic::fence(Ordering::SeqCst);
}

/// Writes only the title's ranges, using the current ownership split under
/// the feed lock. The title already orders a reuse against its previous
/// readers, as required by the ordinary feed's independent copy queue.
fn write_direct_range(feed: &mut Feed, base: Direct, start: usize, from: usize, to: usize, event: Event) {
    if from >= to {
        return;
    }
    let mut cursor = from;
    let mut kept = 0;
    let mut i = feed.cards_own.partition_point(|&(_, end)| end <= from);
    while cursor < to {
        let (lo, hi) = feed.cards_own.get(i).copied().unwrap_or((to, to));
        let end = to.min(lo);
        if end > cursor {
            feed.write_direct(base, start, cursor, end);
            kept += end - cursor;
            count(2 * event as usize, 1);
            count(2 * event as usize + 1, (end - cursor) as u64);
        }
        cursor = end.max(cursor).max(hi);
        i += 1;
    }
    if kept != 0 {
        finish_direct_writes();
    }
    if kept < to - from {
        count(REFUSED, 1);
        count(REFUSED + 1, (to - from - kept) as u64);
    }
}

/// These bytes of title memory, `[address, address + len)`, are final now
/// (`event`: what the title's announcement was). Cut to the heap's range:
/// their copy into the card buffer is queued, with the bytes as they are
/// now, ahead of the next host submission; what lies in the card's own
/// ranges ([`cards_own`]) is refused (counted). Before the card buffer is
/// made they are dropped (counted): its first fill carries them. Called
/// from any title thread.
///
/// Where a range needs upload memory not yet made, the feed's lock is let
/// go while it is made ([`Feed`]) and the announcement goes on from that
/// range with the lock taken again, the ranges worked out again with the
/// card's own ranges as they are then. Each range's bytes are taken and
/// its copy queued in one section of the lock, so a later copy of the same
/// bytes holds later bytes.
pub fn written(address: usize, len: usize, event: Event) {
    if len == 0 || !on() {
        return;
    }
    let end = address.saturating_add(len);
    // Outside the heap, once its range is known: no lock.
    let (start, stop) = (RANGE[0].load(Ordering::Acquire) as usize, RANGE[1].load(Ordering::Acquire) as usize);
    if stop != 0 && (address >= stop || end <= start) {
        return;
    }
    // The heap made: through this thread's lane, with no lock another
    // announcing thread takes.
    if stop != 0 && !DIRECT.load(Ordering::Acquire) && lanes_on() && written_lane(address.max(start), end.min(stop), start, event) {
        // No lane, source, or feed lock held here. The usual submission
        // also drains every lane, including any write arriving afterwards.
        if len >= 512 * 1024 {
            crate::host::offer_idle_heap();
        }
        return;
    }
    // Where the bytes not yet queued begin, and upload memory made for the
    // range there.
    let mut at = address;
    let mut made: Option<Made> = None;
    // Whether this announcement is counted among those refused in part.
    let mut refused = false;
    let time_lock = !clear_batch_opt_enabled() || tracing::enabled!(tracing::Level::DEBUG);
    let opt = heapfeed_opt_enabled();
    loop {
        let mut feed = feed();
        let held = time_lock.then(std::time::Instant::now);
        let Some(heap) = &feed.heap else {
            drop(feed);
            drop(made);
            count(DROPPED, 1);
            count(DROPPED + 1, len as u64);
            return;
        };
        let (start, from, to) = (heap.start, at.max(heap.start), end.min(heap.end));
        if let Some(base) = feed.direct {
            write_direct_range(&mut feed, base, start, from, to, event);
            return;
        }
        if opt && from < to {
            while overlaps_in_flight(&feed.in_flight, from, to) {
                feed = IN_FLIGHT_DONE.wait(feed).unwrap_or_else(|e| e.into_inner());
            }
        }
        // The range that wants upload memory, and where it begins.
        let mut wanted: Option<(Want, usize)> = None;
        // Large disjoint range cut under lock to copy unlocked.
        let mut unlocked_copy: Option<(usize, usize, Piece)> = None;
        if from < to {
            if opt {
                #[cfg(feature = "diagnostics")]
                let can_unlock = feed.model.is_none();
                #[cfg(not(feature = "diagnostics"))]
                let can_unlock = true;
                let mut kept = 0usize;
                let mut stop_at = to;
                // Find the first sub-range [a, b) outside `cards_own` without allocating.
                let mut next_at = from;
                let skip_start = feed.cards_own.partition_point(|&(_, b)| b <= from);
                let mut skip_idx = skip_start;
                while next_at < to {
                    let (a, b) = loop {
                        if let Some(&(sa, sb)) = feed.cards_own.get(skip_idx) {
                            if sa >= to {
                                break (next_at, to);
                            }
                            if sa > next_at {
                                break (next_at, sa);
                            }
                            next_at = next_at.max(sb);
                            skip_idx += 1;
                            if next_at >= to {
                                break (to, to);
                            }
                        } else {
                            break (next_at, to);
                        }
                    };
                    if a >= b {
                        break;
                    }
                    let piece_len = b - a;
                    if can_unlock && piece_len >= UNLOCKED_COPY_MIN_BYTES {
                        match feed.staging.cut_from(piece_len as u64, &mut made) {
                            Ok(piece) => {
                                feed.in_flight.push((a, b));
                                kept += piece_len;
                                stop_at = b;
                                unlocked_copy = Some((a, b, piece));
                                break;
                            }
                            Err(want) => {
                                wanted = Some((want, a));
                                stop_at = a;
                                break;
                            }
                        }
                    } else {
                        match feed.queue(start, a, b, &mut made) {
                            Ok(()) => {
                                kept += piece_len;
                                count(2 * event as usize, 1);
                                count(2 * event as usize + 1, piece_len as u64);
                                #[cfg(feature = "diagnostics")]
                                if let Feed { follow, model: Some(model), .. } = &mut *feed {
                                    follow.stated(a, b, event, model, start);
                                }
                            }
                            Err(want) => {
                                wanted = Some((want, a));
                                stop_at = a;
                                break;
                            }
                        }
                    }
                    next_at = b;
                }
                let passed = stop_at - from;
                if kept < passed {
                    if !refused {
                        count(REFUSED, 1);
                        refused = true;
                    }
                    count(REFUSED + 1, (passed - kept) as u64);
                }
            } else {
                let pieces = outside(from, to, &feed.cards_own);
                let mut kept = 0;
                for (a, b) in pieces {
                    match feed.queue(start, a, b, &mut made) {
                        Ok(()) => {
                            kept += b - a;
                            count(2 * event as usize, 1);
                            count(2 * event as usize + 1, (b - a) as u64);
                            // With the check: the differing runs this covers are stated.
                            #[cfg(feature = "diagnostics")]
                            if let Feed { follow, model: Some(model), .. } = &mut *feed {
                                follow.stated(a, b, event, model, start);
                            }
                        }
                        Err(want) => {
                            wanted = Some((want, a));
                            break;
                        }
                    }
                }
                // The card's own bytes passed over in this section.
                let passed = wanted.as_ref().map_or(to, |w| w.1) - from;
                if kept < passed {
                    if !refused {
                        count(REFUSED, 1);
                        refused = true;
                    }
                    count(REFUSED + 1, (passed - kept) as u64);
                }
            }
        }
        drop(feed);
        if let Some(held) = held {
            count(HELD_US, held.elapsed().as_micros() as u64);
        }
        if let Some((a, b, Piece { buffer, offset, data, arena })) = unlocked_copy {
            let piece_len = b - a;
            let seq = take_ordered(a, data, piece_len);
            {
                let mut guard = self::feed();
                remove_in_flight(&mut guard.in_flight, a, b);
                guard.queued.push(Queued {
                    buffer,
                    offset,
                    arena,
                    at: (a - start) as u64,
                    len: piece_len as u64,
                    seq,
                });
                QUEUED.store(true, Ordering::Release);
                IN_FLIGHT_DONE.notify_all();
            }
            count(2 * event as usize, 1);
            count(2 * event as usize + 1, piece_len as u64);
            if b >= to {
                drop(made.take());
                return;
            }
            at = b;
            continue;
        }
        // Made for a range that came out otherwise: dropped unlocked.
        drop(made.take());
        let Some((want, a)) = wanted else { return };
        match want.make_fed() {
            Some(m) => made = Some(m),
            None => {
                no_upload_memory();
                return;
            }
        }
        at = a;
    }
}

/// Freed transient pages remain readable until the enclosing enqueue.
/// Collect only those final snapshots. Kicks and retained pages still
/// publish individually, and the title never sees a page returned early.
pub struct ReleasedPages {
    ranges: [(usize, usize); 32],
    count: usize,
    bytes: usize,
}

impl ReleasedPages {
    pub fn new() -> Self {
        Self { ranges: [(0, 0); 32], count: 0, bytes: 0 }
    }

    pub fn push(&mut self, start: usize, len: usize) {
        if self.count == self.ranges.len() || len > (2 << 20) - self.bytes {
            self.flush();
        }
        if len == 0 || len > 2 << 20 {
            written(start, len, Event::TransientRelease);
            return;
        }
        self.ranges[self.count] = (start, len);
        self.count += 1;
        self.bytes += len;
    }

    pub fn flush(&mut self) {
        let pages = &self.ranges[..self.count];
        if self.count != 0 && (self.count == 1 || !release_batch(pages, self.bytes)) {
            for &(address, len) in pages {
                written(address, len, Event::TransientRelease);
            }
        }
        self.count = 0;
        self.bytes = 0;
    }
}

impl Default for ReleasedPages {
    fn default() -> Self { Self::new() }
}

pub fn batch_releases() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        cfg!(target_arch = "x86_64") && !cfg!(feature = "diagnostics")
            && std::env::var_os("LARP_TRANSIENT_PAGE_BATCH").is_some_and(|v| v == "1")
            && crate::safecopy::r422_dirty_opt_enabled() && !prestage::enabled()
    })
}

/// Reserve once from this writer's arena. An allocation miss, a partially
/// covered page or a card-owned byte falls back before anything is queued.
fn release_batch(pages: &[(usize, usize)], bytes: usize) -> bool {
    if !batch_releases() || !on() || !lanes_on() || DIRECT.load(Ordering::Acquire) {
        return false;
    }
    let stop = RANGE[1].load(Ordering::Acquire) as usize;
    let start = RANGE[0].load(Ordering::Acquire) as usize;
    let mut mask = 0u64;
    for &(src, len) in pages {
        let Some(end) = src.checked_add(len) else { return false };
        if src < start || end > stop || len == 0 {
            return false;
        }
        for stripe in (src >> ORDER_SHIFT)..=((end - 1) >> ORDER_SHIFT) {
            mask |= 1 << (stripe % ORDER_STRIPES);
        }
    }
    LANE.try_with(|lane| {
        let mut lane = lane.lock().unwrap_or_else(|e| e.into_inner());
        let gen_at_cut = OWN_GEN.load(Ordering::Acquire);
        if lane.own_gen != gen_at_cut {
            lane.own = OWN.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
            lane.own_gen = gen_at_cut;
        }
        if pages.iter().any(|&(src, len)| overlaps_cards_own(&lane.own, src, src + len)) {
            return false;
        }
        let Ok(piece) = lane.staging.cut(bytes as u64) else { return false };
        let zone = larp_tracy::zone!("heap feed: batch final transient pages");
        lane.staging.split(&piece, pages.len() as u32);
        lane.queued.reserve(pages.len());
        // Acquire in the same order as ordered(). Every source is protected
        // until the snapshots have a contiguous sequence interval. A submit
        // cut cannot split the interval or consume an unfinished upload.
        const _: () = assert!(ORDER_STRIPES == 64);
        let mut locks = [const { None }; ORDER_STRIPES];
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            locks[i] = Some(ORDER[i].lock().unwrap_or_else(|e| e.into_inner()));
        }
        let mut offset = 0usize;
        let mut fence = false;
        for &(src, len) in pages {
            let dest = piece.data.wrapping_add(offset);
            match crate::safecopy::copy_known_wc_unfenced(src as *const u8, dest, len) {
                Some(streamed) => fence |= streamed,
                // The fault handler has fenced any partial stores. Retry
                // only this page, preserving the normal zero-fill rule.
                None => take(src, dest, len),
            }
            offset += len;
        }
        #[cfg(target_arch = "x86_64")]
        if fence {
            // SAFETY: baseline SSE2. Complete the stores before publication.
            unsafe { std::arch::x86_64::_mm_sfence() };
        }
        let seq = SEQ.fetch_add(pages.len() as u64, Ordering::Relaxed);
        drop(locks);
        let mut offset = piece.offset;
        for (i, &(src, len)) in pages.iter().enumerate() {
            lane.queued.push(Queued {
                buffer: piece.buffer.clone(), offset, arena: piece.arena,
                at: (src - start) as u64, len: len as u64, seq: seq + i as u64,
            });
            offset += len as u64;
        }
        QUEUED.store(true, Ordering::Release);
        drop(lane);
        count(2 * Event::TransientRelease as usize, pages.len() as u64);
        count(2 * Event::TransientRelease as usize + 1, bytes as u64);
        zone.text(format_args!("pages={} bytes={bytes}", pages.len()));
        true
    }).unwrap_or(false)
}

/// Batched counterpart of [`written`] for callers that emit many spans under
/// the same [`Event`] (such as `heap_events::view_finished`). Acquires the
/// feed lock once for the whole batch on the fast path, falling back to
/// [`written`] for any tail ranges if staging memory needs allocation.
pub fn written_batch(ranges: &[(usize, usize)], event: Event) {
    if ranges.is_empty() || !on() {
        return;
    }
    if !clear_batch_opt_enabled() {
        for &(address, len) in ranges {
            written(address, len, event);
        }
        return;
    }
    let (start_hint, stop_hint) = (RANGE[0].load(Ordering::Acquire) as usize, RANGE[1].load(Ordering::Acquire) as usize);
    if stop_hint != 0 && lanes_on() {
        for &(address, len) in ranges {
            written(address, len, event);
        }
        return;
    }
    let mut resume_from: Option<usize> = None;
    let time_lock = tracing::enabled!(tracing::Level::DEBUG);
    {
        let mut feed = feed();
        let held = time_lock.then(std::time::Instant::now);
        let Some(heap) = &feed.heap else {
            drop(feed);
            for &(_, len) in ranges {
                if len != 0 {
                    count(DROPPED, 1);
                    count(DROPPED + 1, len as u64);
                }
            }
            return;
        };
        let (heap_start, heap_end) = (heap.start, heap.end);
        let mut made: Option<Made> = None;
        for (idx, &(address, len)) in ranges.iter().enumerate() {
            if len == 0 {
                continue;
            }
            let end = address.saturating_add(len);
            if stop_hint != 0 && (address >= stop_hint || end <= start_hint) {
                continue;
            }
            let (from, to) = (address.max(heap_start), end.min(heap_end));
            if from >= to {
                continue;
            }
            if heapfeed_opt_enabled() {
                while overlaps_in_flight(&feed.in_flight, from, to) {
                    feed = IN_FLIGHT_DONE.wait(feed).unwrap_or_else(|e| e.into_inner());
                }
                let mut kept = 0usize;
                let mut need_alloc = false;
                let mut next_at = from;
                let mut skip_idx = feed.cards_own.partition_point(|&(_, b)| b <= from);
                while next_at < to {
                    let (a, b) = loop {
                        if let Some(&(sa, sb)) = feed.cards_own.get(skip_idx) {
                            if sa >= to {
                                break (next_at, to);
                            }
                            if sa > next_at {
                                break (next_at, sa);
                            }
                            next_at = next_at.max(sb);
                            skip_idx += 1;
                            if next_at >= to {
                                break (to, to);
                            }
                        } else {
                            break (next_at, to);
                        }
                    };
                    if a >= b {
                        break;
                    }
                    match feed.queue(heap_start, a, b, &mut made) {
                        Ok(()) => {
                            kept += b - a;
                            count(2 * event as usize, 1);
                            count(2 * event as usize + 1, (b - a) as u64);
                            #[cfg(feature = "diagnostics")]
                            if let Feed { follow, model: Some(model), .. } = &mut *feed {
                                follow.stated(a, b, event, model, heap_start);
                            }
                        }
                        Err(_) => {
                            need_alloc = true;
                            break;
                        }
                    }
                    next_at = b;
                }
                if need_alloc {
                    resume_from = Some(idx);
                    break;
                }
                let passed = to - from;
                if kept < passed {
                    count(REFUSED, 1);
                    count(REFUSED + 1, (passed - kept) as u64);
                }
                continue;
            }
            let pieces = outside(from, to, &feed.cards_own);
            let mut kept = 0;
            let mut need_alloc = false;
            for (a, b) in pieces {
                match feed.queue(heap_start, a, b, &mut made) {
                    Ok(()) => {
                        kept += b - a;
                        count(2 * event as usize, 1);
                        count(2 * event as usize + 1, (b - a) as u64);
                        #[cfg(feature = "diagnostics")]
                        if let Feed { follow, model: Some(model), .. } = &mut *feed {
                            follow.stated(a, b, event, model, heap_start);
                        }
                    }
                    Err(_) => {
                        need_alloc = true;
                        break;
                    }
                }
            }
            if need_alloc {
                resume_from = Some(idx);
                break;
            }
            let passed = to - from;
            if kept < passed {
                count(REFUSED, 1);
                count(REFUSED + 1, (passed - kept) as u64);
            }
        }
        drop(feed);
        if let Some(held) = held {
            count(HELD_US, held.elapsed().as_micros() as u64);
        }
    }
    if let Some(idx) = resume_from {
        for &(address, len) in &ranges[idx..] {
            written(address, len, event);
        }
    }
}

/// The layer itself wrote title memory `[at, at + len)` on the CPU (a value
/// a title list writes when it has run, what a card wrote put back, a title
/// copy carried out in memory: `crate::watch::our_write`,
/// `crate::queue::Written`): what of it lies in the fed heap goes up to the
/// card buffer as an announcement does, since title memory is the truth of
/// every byte the CPU writes there.
pub(crate) fn layer_wrote(at: usize, len: usize) {
    let (start, end) = (RANGE[0].load(Ordering::Acquire) as usize, RANGE[1].load(Ordering::Acquire) as usize);
    if end != 0 && at < end && at.saturating_add(len) > start {
        written(at, len, Event::Layer);
    }
}

/// The set of title address ranges `[from, to)` the card alone writes (the
/// title's frame heaps 4 and 5) is now `ranges`: what an announcement holds
/// there is refused ([`written`]). The hooks tell it at each frame flip.
pub fn cards_own(ranges: &[(usize, usize)]) {
    let mut own: Vec<(usize, usize)> = ranges.iter().copied().filter(|&(a, b)| a < b).collect();
    own.sort_unstable();
    let mut joined: Vec<(usize, usize)> = Vec::with_capacity(own.len());
    for (a, b) in own {
        match joined.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => joined.push((a, b)),
        }
    }
    *OWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(joined.clone()));
    OWN_GEN.fetch_add(1, Ordering::Release);
    let old = std::mem::replace(&mut feed().cards_own, joined);
    drop(old);
}

/// The heap's named parts are now `named` (the title's frame heaps' buffers
/// and pools, as the hooks know them): the check reports the bytes that
/// differ by them. The hooks tell it at each frame flip.
pub fn regions(named: &[Region]) {
    #[cfg(feature = "diagnostics")]
    if check_on() {
        let mut feed = feed();
        if feed.regions.len() != named.len() || feed.regions.iter().zip(named).any(|(a, b)| (a.from, a.to) != (b.from, b.to)) {
            feed.regions = named.to_vec();
        }
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = named;
}

/// The title's frame heaps flipped (after the flip's own [`written`]
/// calls): with the check, title memory is compared with what went up, the
/// flip is counted ([`FLIPS`]), and the differing ranges of lists' reads
/// that are followed far enough are settled ([`Follow::flipped`]).
pub fn flipped() {
    #[cfg(feature = "diagnostics")]
    crate::passrec::flip();
    #[cfg(feature = "diagnostics")]
    if check_on() && on() {
        check();
        let flips = FLIPS.fetch_add(1, Ordering::Relaxed) + 1;
        let lines = feed().follow.flipped(flips);
        for line in lines {
            tracing::debug!("{line}");
        }
    }
}

/// The check's counts since the last report: flips checked, bytes that
/// differed, the 4 KiB pages they lay in, and of the bytes those in the
/// card's own ranges.
#[cfg(feature = "diagnostics")]
static CHECKED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// At a flip, with the check: title memory over the heap's range but the
/// transient pool against the model, under the feed's lock (no announcement
/// changes either meanwhile). One line when something differs: the bytes,
/// the 4 KiB pages they lie in, those in the card's own ranges, and the
/// first sixteen differing bytes with what went up and what is there now.
#[cfg(feature = "diagnostics")]
fn check() {
    const CHUNK: usize = 1 << 20;
    let feed = feed();
    let (Some(heap), Some(model)) = (&feed.heap, &feed.model) else { return };
    let transient = (TRANSIENT[0].load(Ordering::Relaxed) as usize, TRANSIENT[1].load(Ordering::Relaxed) as usize);
    // Not before the transient pool is known: its pages would be compared.
    if transient.0 >= transient.1 {
        return;
    }
    let skip = [transient];
    // The bytes that differ, by named part; the last count is of those in
    // none.
    let mut by_part = vec![0u64; feed.regions.len() + 1];
    let own = |at: usize| {
        let i = feed.cards_own.partition_point(|&(_, b)| b <= at);
        feed.cards_own.get(i).is_some_and(|&(a, _)| a <= at)
    };
    let mut now = vec![0u8; CHUNK];
    let (mut bytes, mut pages, mut in_own, mut unread) = (0u64, 0u64, 0u64, 0u64);
    let mut last_page = usize::MAX;
    // The first differing bytes: the address, what went up, what title
    // memory holds.
    let mut first: Vec<(usize, u8, u8)> = Vec::new();
    for (a, b) in outside(heap.start, heap.end, &skip) {
        let mut at = a;
        while at < b {
            let n = (b - at).min(CHUNK);
            let now = &mut now[..n];
            if !crate::safecopy::copy_known(at as *const u8, now.as_mut_ptr(), n) && !crate::host::read_title(at as *const u8, now) {
                unread += n as u64;
                at += n;
                continue;
            }
            let was = &model[at - heap.start..at - heap.start + n];
            if now != was {
                for (i, (&is, &went)) in now.iter().zip(was).enumerate().filter(|(_, (x, y))| x != y) {
                    let address = at + i;
                    bytes += 1;
                    if address >> 12 != last_page {
                        last_page = address >> 12;
                        pages += 1;
                    }
                    in_own += u64::from(own(address));
                    let part = feed.regions.iter().position(|r| (r.from..r.to).contains(&address));
                    by_part[part.unwrap_or(feed.regions.len())] += 1;
                    if first.len() < 16 {
                        first.push((address, went, is));
                    }
                }
            }
            at += n;
        }
    }
    let parts: Vec<String> = by_part
        .iter()
        .enumerate()
        .filter(|(_, n)| **n > 0)
        .map(|(i, n)| format!("{} {n}", feed.regions.get(i).map_or("elsewhere in the heap", |r| r.name)))
        .collect();
    drop(feed);
    for (c, v) in CHECKED.iter().zip([1, bytes, pages, in_own]) {
        c.fetch_add(v, Ordering::Relaxed);
    }
    if bytes > 0 || unread > 0 {
        let first: Vec<String> = first.iter().map(|(a, went, is)| format!("{a:#x} {went:02x}>{is:02x}")).collect();
        tracing::debug!(
            "the fed graphics heap at the flip: {bytes} bytes of title memory differ from what went up, in {pages} pages \
             of 4 KiB, {in_own} of them in the card's own ranges; by part: {}; the first (address, the byte that went \
             up > the byte there now) {}; {unread} bytes could not be read",
            parts.join(", "),
            first.join(", ")
        );
    }
}

/// The frame heaps' flips since the check began ([`flipped`]): the clock
/// the check measures lists and announcements by. The title records the
/// lists of frame k between the flip that begins k and the next one, and
/// states frame k's frame-heap bytes final at its write-back job (after
/// the first flip) and at the next flip's ranges.
#[cfg(feature = "diagnostics")]
static FLIPS: AtomicU64 = AtomicU64::new(0);

/// A program whose bind asked for a range: its stage and the first 8 bytes
/// of its hash, as other lines print programs.
#[cfg(feature = "diagnostics")]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Program {
    stage: &'static str,
    hash: u64,
}

#[cfg(feature = "diagnostics")]
fn program_words(program: Option<Program>) -> String {
    match program {
        Some(p) => format!("{} {:016x}", p.stage, p.hash),
        None => "no program (a bind outside a stage's roots and tables)".to_owned(),
    }
}

#[cfg(feature = "diagnostics")]
thread_local! {
    /// With the check: the program whose stage this thread binds
    /// ([`Binding`]).
    static PROGRAM: std::cell::Cell<Option<Program>> = const { std::cell::Cell::new(None) };
    /// With the check: the submission this thread prepares: its host
    /// queue ([`Submitting`], `usize::MAX` none), and whether its lists are
    /// a part a queue held behind a wait and released ([`Released`]).
    static SUBMITTING: std::cell::Cell<(usize, bool)> = const { std::cell::Cell::new((usize::MAX, false)) };
}

/// With the check, while a stage of a draw or dispatch is bound
/// (`crate::draw`, `State::bind`): the asks of the fed heap this thread
/// makes meanwhile are that stage's program's. Nothing without the check.
#[cfg(feature = "diagnostics")]
#[must_use]
pub(crate) struct Binding(Option<Option<Program>>);

#[cfg(feature = "diagnostics")]
impl Binding {
    /// The stage `stage` of the program whose hash is `hash` (as logged).
    pub(crate) fn stage(stage: &'static str, hash: &str) -> Binding {
        if !check_on() {
            return Binding(None);
        }
        let hash = hash.get(..16).and_then(|h| u64::from_str_radix(h, 16).ok()).unwrap_or(0);
        Binding(Some(PROGRAM.replace(Some(Program { stage, hash }))))
    }
}

#[cfg(feature = "diagnostics")]
impl Drop for Binding {
    fn drop(&mut self) {
        if let Some(before) = self.0.take() {
            PROGRAM.set(before);
        }
    }
}

/// With the check, while `Host::submit` prepares a submission on this
/// thread: the host queue its lists go to (`crate::queues`).
#[cfg(feature = "diagnostics")]
#[must_use]
pub(crate) struct Submitting(Option<usize>);

#[cfg(feature = "diagnostics")]
impl Submitting {
    pub(crate) fn to(queue: usize) -> Submitting {
        if !check_on() {
            return Submitting(None);
        }
        let (before, held) = SUBMITTING.get();
        SUBMITTING.set((queue, held));
        Submitting(Some(before))
    }
}

#[cfg(feature = "diagnostics")]
impl Drop for Submitting {
    fn drop(&mut self) {
        if let Some(before) = self.0.take() {
            SUBMITTING.set((before, SUBMITTING.get().1));
        }
    }
}

/// With the check, while a part a queue held behind a wait is submitted
/// (`crate::queue::release_held`): its lists are such a part.
#[cfg(feature = "diagnostics")]
#[must_use]
pub(crate) struct Released(Option<bool>);

#[cfg(feature = "diagnostics")]
impl Released {
    pub(crate) fn part() -> Released {
        if !check_on() {
            return Released(None);
        }
        let (queue, before) = SUBMITTING.get();
        SUBMITTING.set((queue, true));
        Released(Some(before))
    }
}

#[cfg(feature = "diagnostics")]
impl Drop for Released {
    fn drop(&mut self) {
        if let Some(before) = self.0.take() {
            SUBMITTING.set((SUBMITTING.get().0, before));
        }
    }
}

/// Who asked for a range: the bind's kind (`crate::askwhy`), and the
/// program whose bind it was.
#[cfg(feature = "diagnostics")]
type Asker = (&'static str, Option<Program>);

/// With the check: the ranges of the fed heap a list's binds read (each
/// ask of the fed heap's copy, `Shadow::refresh`), each once, compared with
/// the model at the list's submission ([`Reads::check`]). Left out: asks
/// that declare no size, asks of what the card writes (unordered views, a
/// copy's destination), asks spanning a whole copy, and asks of more than
/// [`reads::WIDEST`] bytes (a view of a pool, a frame heap or the heap
/// itself that its stage reads a part of by an index: most of it is other
/// lists' memory, some still being written), each counted. A range asked
/// for twice in a list is its first asker's.
#[cfg(feature = "diagnostics")]
#[derive(Default)]
pub(crate) struct Reads {
    /// The first address, the bytes, and who asked.
    ranges: Vec<(u64, u64, Asker)>,
    seen: std::collections::HashSet<(u64, u64)>,
    /// [`FLIPS`] when the first range was noted: the frame the list's
    /// binds were recorded in.
    recorded: u64,
}

/// The reads' counts since the last report: ranges compared and their
/// bytes; ranges that differed, their differing bytes, and of the ranges
/// those in the transient pool; asks left out for no size, for their kind;
/// ranges cut for the card's own memory; ranges that could not be read;
/// asks left out for their width.
#[cfg(feature = "diagnostics")]
static READS: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];
#[cfg(feature = "diagnostics")]
mod reads {
    pub(super) const RANGES: usize = 0;
    pub(super) const BYTES: usize = 1;
    pub(super) const DIFFER: usize = 2;
    pub(super) const DIFFER_BYTES: usize = 3;
    pub(super) const DIFFER_TRANSIENT: usize = 4;
    pub(super) const NO_SIZE: usize = 5;
    pub(super) const KIND: usize = 6;
    pub(super) const OWN: usize = 7;
    pub(super) const UNREAD: usize = 8;
    pub(super) const WIDE: usize = 9;
    /// The bytes of the widest ask compared.
    pub(super) const WIDEST: u64 = 1 << 20;
    /// The differing ranges said in full between two reports, at most:
    /// this many for each part of the heap, none of them said before (the
    /// ranges of a run's start do not use up the world's).
    pub(super) const SAID_MOST: u32 = 8;
    /// And in a whole run, at most: each differing range is looked for
    /// among those said.
    pub(super) const SAID_IN_ALL: usize = 1024;
    /// The readers the report names, the most differing ranges first.
    pub(super) const READERS_SAID: usize = 16;
}

/// The list being submitted, for the check ([`Reads::check`]): its host
/// queue (`usize::MAX`: not known), whether it is a part a queue held and
/// released, its submission's number (`crate::host::started`), and
/// [`FLIPS`] when its binds were recorded.
#[cfg(feature = "diagnostics")]
#[derive(Clone, Copy)]
struct Sent {
    queue: usize,
    held: bool,
    number: u64,
    recorded: u64,
}

/// A reader of a differing range in the tally: who asked, the heap's part,
/// the host queue, whether the list was a released part, and whether it was
/// submitted after a flip that followed the recording of its binds.
#[cfg(feature = "diagnostics")]
type ReaderKey = (Asker, &'static str, usize, bool, bool);

/// The differing ranges and their differing bytes since the last report, by
/// reader.
#[cfg(feature = "diagnostics")]
static READS_BY: Mutex<Vec<(ReaderKey, (u64, u64))>> = Mutex::new(Vec::new());

/// The differing ranges said in full so far (their first address and
/// bytes), and how many of each part of the heap since the last report
/// ([`reads::SAID_MOST`]).
#[cfg(feature = "diagnostics")]
type Said = (Vec<(usize, usize)>, Vec<(&'static str, u32)>);
#[cfg(feature = "diagnostics")]
static READS_SAID: Mutex<Said> = Mutex::new((Vec::new(), Vec::new()));

/// Whether the differing range `[a, b)` in `part` is to be said in full:
/// not said before, and its part's count not full.
#[cfg(feature = "diagnostics")]
fn say(a: usize, b: usize, part: &'static str) -> bool {
    let mut said = READS_SAID.lock().unwrap_or_else(|e| e.into_inner());
    let (ranges, parts) = &mut *said;
    if ranges.len() >= reads::SAID_IN_ALL || ranges.contains(&(a, b - a)) {
        return false;
    }
    let at = match parts.iter().position(|(p, _)| *p == part) {
        Some(at) => at,
        None => {
            parts.push((part, 0));
            parts.len() - 1
        }
    };
    if parts[at].1 >= reads::SAID_MOST {
        return false;
    }
    parts[at].1 += 1;
    ranges.push((a, b - a));
    true
}

#[cfg(feature = "diagnostics")]
impl Reads {
    /// A bind asks for `len` bytes at title address `address` of the fed
    /// heap (cut to the heap's end), by `ask`, for the program this thread
    /// binds ([`Binding`]).
    pub(crate) fn note(&mut self, address: u64, len: u64, ask: crate::askwhy::Ask) {
        use crate::askwhy::Who;
        if matches!(ask.who(), Who::RootUav | Who::TableUav | Who::CopyDest | Who::HeapViews | Who::RtWhole) {
            READS[reads::KIND].fetch_add(1, Ordering::Relaxed);
            return;
        }
        let Some(declared) = ask.declared() else {
            READS[reads::NO_SIZE].fetch_add(1, Ordering::Relaxed);
            return;
        };
        let len = len.min(declared);
        if len > reads::WIDEST {
            READS[reads::WIDE].fetch_add(1, Ordering::Relaxed);
            return;
        }
        if len != 0 && self.seen.insert((address, len)) {
            if self.ranges.is_empty() {
                self.recorded = FLIPS.load(Ordering::Relaxed);
            }
            self.ranges.push((address, len, (ask.who_words(), PROGRAM.get())));
        }
    }

    /// At the list's submission, before the copies queued are sent: each
    /// range's bytes in title memory against the model, the submission
    /// as this thread prepares it ([`Submitting`], [`Released`]).
    pub(crate) fn check(&mut self) {
        if !self.ranges.is_empty() {
            let (queue, held) = SUBMITTING.get();
            compare(&self.ranges, Sent { queue, held, number: crate::host::started(), recorded: self.recorded });
        }
        self.ranges.clear();
        self.seen.clear();
    }

    /// At the list's reset.
    pub(crate) fn reuse(&mut self) {
        use crate::host::Reuse;
        self.ranges.reuse();
        self.seen.reuse();
    }
}

/// Differing bytes less than this far apart are one run.
#[cfg(feature = "diagnostics")]
const RUN_GAP: usize = 16;
/// The runs of a differing range said and followed, at most: its first.
#[cfg(feature = "diagnostics")]
const RUNS: usize = 8;
/// The bytes of title memory kept from a run's start at the submission,
/// against which an announcement's are held ([`Stated::same`]).
#[cfg(feature = "diagnostics")]
const SAMPLE: usize = 16;
/// The flips after a submission over which its differing ranges are
/// followed: as many as a frame heap has buffers at most, so a range of a
/// frame heap is not followed into its buffer's next frame.
#[cfg(feature = "diagnostics")]
const FOLLOW_FLIPS: u64 = 3;
/// The differing ranges followed at once, at most; more are counted.
#[cfg(feature = "diagnostics")]
const FOLLOW_MOST: usize = 4096;

/// An announcement ([`written`]) that covered the first byte of a run of
/// differing bytes after the list's submission.
#[cfg(feature = "diagnostics")]
#[derive(Clone, Copy)]
struct Stated {
    event: Event,
    /// Whether the list's flight had landed (`crate::host::finished`).
    landed: bool,
    /// Flips between the submission and the announcement.
    flips: u64,
    /// Whether the announcement carried, from the run's start, the bytes
    /// title memory held at the submission: the bytes the list was sent
    /// beside are the ones the title stated final then.
    same: bool,
}

/// A run of differing bytes of a followed range: title memory `[from, to)`,
/// the first [`SAMPLE`] bytes from `from` at the submission (`n` of them),
/// and the first announcement that covered `from`.
#[cfg(feature = "diagnostics")]
struct Run {
    from: usize,
    to: usize,
    now: [u8; SAMPLE],
    n: u8,
    stated: Option<Stated>,
}

/// A differing range of a list's reads, followed from the list's
/// submission until each of its runs is stated or [`FOLLOW_FLIPS`] flips
/// have passed.
#[cfg(feature = "diagnostics")]
struct Followed {
    /// Its number in the lines.
    id: u64,
    /// Whether the range was said in full: its outcome is said too.
    said: bool,
    /// Title memory `[at, at + len)`, in the heap's part `part`.
    at: usize,
    len: usize,
    part: &'static str,
    asker: Asker,
    sent: Sent,
    /// [`FLIPS`] at the submission.
    flip: u64,
    runs: Vec<Run>,
    /// The range's runs beyond those followed.
    more: u32,
}

#[cfg(feature = "diagnostics")]
impl Followed {
    /// The line said when a range said in full is settled.
    fn line(&self) -> String {
        let stated = self.runs.iter().filter(|r| r.stated.is_some()).count();
        let runs: Vec<String> = self
            .runs
            .iter()
            .map(|r| {
                let place = format!("+{:#x} ({} bytes)", r.from - self.at, r.to - r.from);
                match r.stated {
                    None => format!("{place}: not stated"),
                    Some(s) => format!(
                        "{place}: {} {} {} flips after the submission, {} bytes",
                        s.event.words(),
                        if s.landed { "after its flight landed," } else { "before its flight landed," },
                        s.flips,
                        if s.same { "the same" } else { "other" },
                    ),
                }
            })
            .collect();
        format!(
            "the fed graphics heap's range {} ({:#x} bytes at {:#x} in {}, read by a {} of {}, submission {}) followed to the \
             title's statements: {stated} of its first {} runs of differing bytes (of {}) stated by the flip {FOLLOW_FLIPS} \
             after the submission: {}",
            self.id,
            self.len,
            self.at,
            self.part,
            self.asker.0,
            program_words(self.asker.1),
            self.sent.number,
            self.runs.len(),
            self.runs.len() + self.more as usize,
            runs.join(", "),
        )
    }
}

/// The outcome of a settled range, by its first run: stated before the
/// list's flight landed (the same bytes, other bytes), after it landed and
/// before the next flip (same, other), by flip [`FOLLOW_FLIPS`] (same,
/// other), or not by then.
#[cfg(feature = "diagnostics")]
const OUTCOMES: usize = 7;

#[cfg(feature = "diagnostics")]
fn outcome(stated: Option<Stated>) -> usize {
    match stated {
        Some(s) if !s.landed => usize::from(!s.same),
        Some(s) if s.flips == 0 => 2 + usize::from(!s.same),
        Some(s) => 4 + usize::from(!s.same),
        None => 6,
    }
}

/// The ranges settled since the last report, by the heap's part, whether
/// the list was submitted after a flip that followed its recording, and
/// whether it was a released part ([`outcome`]); and the differing ranges
/// not followed ([`FOLLOW_MOST`]).
#[cfg(feature = "diagnostics")]
type OutcomeKey = (&'static str, bool, bool);
#[cfg(feature = "diagnostics")]
static SETTLED: Mutex<Vec<(OutcomeKey, [u64; OUTCOMES])>> = Mutex::new(Vec::new());
#[cfg(feature = "diagnostics")]
static UNFOLLOWED: AtomicU64 = AtomicU64::new(0);

/// The differing ranges being followed, under the feed's lock: a range is
/// added at its list's submission ([`compare`]), every announcement queued
/// marks the runs whose first byte it covers ([`Follow::stated`]), and at
/// each flip the ranges whose runs are all stated, or whose
/// [`FOLLOW_FLIPS`] flips have passed, are settled ([`Follow::flipped`]).
#[cfg(feature = "diagnostics")]
struct Follow {
    ranges: Vec<Followed>,
    /// Each followed run's first byte, its range's place in `ranges` and
    /// its place in that range's runs; sorted by the first byte when
    /// `sorted`.
    index: Vec<(usize, u32, u8)>,
    sorted: bool,
    next: u64,
}

#[cfg(feature = "diagnostics")]
impl Follow {
    const fn new() -> Follow {
        Follow { ranges: Vec::new(), index: Vec::new(), sorted: true, next: 0 }
    }

    /// A differing range `[at, at + now.len())` of a list's reads at its
    /// submission: `runs` its first runs of differing bytes (offsets from
    /// `at`), `more` the others, `now` title memory over it. Its number,
    /// unless [`FOLLOW_MOST`] are followed already.
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        at: usize,
        now: &[u8],
        part: &'static str,
        asker: Asker,
        sent: Sent,
        runs: &[(usize, usize)],
        more: u32,
        said: bool,
    ) -> Option<u64> {
        if self.ranges.len() >= FOLLOW_MOST {
            UNFOLLOWED.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let id = self.next;
        self.next += 1;
        let place = self.ranges.len() as u32;
        let index = &mut self.index;
        let runs = runs
            .iter()
            .enumerate()
            .map(|(k, &(from, to))| {
                let n = SAMPLE.min(now.len() - from);
                let mut sample = [0; SAMPLE];
                sample[..n].copy_from_slice(&now[from..from + n]);
                index.push((at + from, place, k as u8));
                Run { from: at + from, to: at + to, now: sample, n: n as u8, stated: None }
            })
            .collect();
        self.sorted = false;
        self.ranges.push(Followed {
            id,
            said,
            at,
            len: now.len(),
            part,
            asker,
            sent,
            flip: FLIPS.load(Ordering::Relaxed),
            runs,
            more,
        });
        Some(id)
    }

    /// An announcement `event` of `[from, to)` was queued, its bytes now in
    /// `model` (the heap's from `start`): each followed run whose first
    /// byte it covers and that nothing stated yet is stated by it.
    fn stated(&mut self, from: usize, to: usize, event: Event, model: &[u8], start: usize) {
        if self.index.is_empty() {
            return;
        }
        if !self.sorted {
            self.index.sort_unstable_by_key(|r| r.0);
            self.sorted = true;
        }
        let Follow { ranges, index, .. } = self;
        let (flips, finished) = (FLIPS.load(Ordering::Relaxed), crate::host::finished());
        let first = index.partition_point(|r| r.0 < from);
        for &(at, place, k) in index[first..].iter().take_while(|r| r.0 < to) {
            let range = &mut ranges[place as usize];
            let run = &mut range.runs[usize::from(k)];
            if run.stated.is_some() {
                continue;
            }
            let n = usize::from(run.n).min(to - at);
            run.stated = Some(Stated {
                event,
                landed: finished >= range.sent.number,
                flips: flips.saturating_sub(range.flip),
                same: model[at - start..at - start + n] == run.now[..n],
            });
        }
    }

    /// Flip `now` ([`FLIPS`]): the ranges whose runs are all stated, or
    /// whose [`FOLLOW_FLIPS`] flips have passed, are settled and counted;
    /// the lines of those said in full come back.
    fn flipped(&mut self, now: u64) -> Vec<String> {
        let mut lines = Vec::new();
        let before = self.ranges.len();
        let mut settled = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
        self.ranges.retain(|r| {
            if now < r.flip + FOLLOW_FLIPS && r.runs.iter().any(|run| run.stated.is_none()) {
                return true;
            }
            let key = (r.part, r.flip > r.sent.recorded, r.sent.held);
            let at = match settled.iter().position(|(k, _)| *k == key) {
                Some(at) => at,
                None => {
                    settled.push((key, [0; OUTCOMES]));
                    settled.len() - 1
                }
            };
            settled[at].1[outcome(r.runs.first().and_then(|run| run.stated))] += 1;
            if r.said {
                lines.push(r.line());
            }
            false
        });
        if self.ranges.len() != before {
            self.index.clear();
            for (place, r) in self.ranges.iter().enumerate() {
                for (k, run) in r.runs.iter().enumerate() {
                    self.index.push((run.from, place as u32, k as u8));
                }
            }
            self.sorted = false;
        }
        lines
    }
}

/// The ranges a list being submitted reads in the fed heap (the first
/// address, the bytes, who asked), outside the card's own: title memory now
/// against the model, under the feed's lock (every announcement so far is
/// in the model, and its copy goes ahead of the submission). A range that
/// differs is counted by its reader ([`ReaderKey`]), followed ([`Follow`]),
/// and the first [`reads::SAID_MOST`] apart ones of each part since the
/// last report are said with
/// the list's submission, the runs of differing bytes, and sixteen bytes of
/// both from the first that differs.
#[cfg(feature = "diagnostics")]
fn compare(ranges: &[(u64, u64, Asker)], sent: Sent) {
    let add = |at: usize, n: u64| {
        READS[at].fetch_add(n, Ordering::Relaxed);
    };
    let mut feed = feed();
    let Feed { heap, model, follow, cards_own, regions, .. } = &mut *feed;
    let (Some(heap), Some(model)) = (heap.as_ref(), model.as_ref()) else { return };
    let transient = (TRANSIENT[0].load(Ordering::Relaxed) as usize, TRANSIENT[1].load(Ordering::Relaxed) as usize);
    let late = FLIPS.load(Ordering::Relaxed).saturating_sub(sent.recorded);
    let mut now: Vec<u8> = Vec::new();
    for &(address, len, asker) in ranges {
        let (from, to) = ((address as usize).max(heap.start), (address.saturating_add(len) as usize).min(heap.end));
        if from >= to {
            continue;
        }
        let pieces = outside(from, to, cards_own.as_slice());
        if pieces.iter().map(|&(a, b)| b - a).sum::<usize>() < to - from {
            add(reads::OWN, 1);
        }
        for (a, b) in pieces {
            now.resize(b - a, 0);
            if !crate::safecopy::copy_known(a as *const u8, now.as_mut_ptr(), b - a) && !crate::host::read_title(a as *const u8, &mut now) {
                add(reads::UNREAD, 1);
                continue;
            }
            add(reads::RANGES, 1);
            add(reads::BYTES, (b - a) as u64);
            let went = &model[a - heap.start..b - heap.start];
            if now.as_slice() == went {
                continue;
            }
            // The differing bytes, and their runs (offsets from `a`): the
            // first [`RUNS`] kept, the others counted.
            let mut runs: Vec<(usize, usize)> = Vec::new();
            let (mut differing, mut more, mut end, mut kept) = (0u64, 0u32, None::<usize>, false);
            for (i, _) in now.iter().zip(went).enumerate().filter(|(_, (x, y))| x != y) {
                differing += 1;
                if end.is_some_and(|e| i < e + RUN_GAP) {
                    if kept && let Some(run) = runs.last_mut() {
                        run.1 = i + 1;
                    }
                } else {
                    kept = runs.len() < RUNS;
                    if kept {
                        runs.push((i, i + 1));
                    } else {
                        more += 1;
                    }
                }
                end = Some(i + 1);
            }
            let first = runs.first().map_or(0, |r| r.0);
            let in_transient = (transient.0..transient.1).contains(&a);
            let part = if in_transient {
                "the transient pool"
            } else {
                regions.iter().find(|r| (r.from..r.to).contains(&a)).map_or("elsewhere in the heap", |r| r.name)
            };
            add(reads::DIFFER, 1);
            add(reads::DIFFER_BYTES, differing);
            add(reads::DIFFER_TRANSIENT, u64::from(in_transient));
            {
                let key = (asker, part, sent.queue, sent.held, late > 0);
                let mut by = READS_BY.lock().unwrap_or_else(|e| e.into_inner());
                match by.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, n)) => {
                        n.0 += 1;
                        n.1 += differing;
                    }
                    None => by.push((key, (1, differing))),
                }
            }
            let said = say(a, b, part);
            let id = follow.add(a, &now, part, asker, sent, &runs, more, said);
            if said {
                let hex = |bytes: &[u8]| bytes[first..bytes.len().min(first + 16)].iter().map(|b| format!("{b:02x}")).collect::<String>();
                let places: Vec<String> = runs.iter().map(|&(x, y)| format!("+{x:#x} ({} bytes)", y - x)).collect();
                tracing::warn!(
                    "the fed graphics heap at a list's submission (frame {}, submission {} to the {} queue{}, {late} flips after \
                     its binds were recorded): the {:#x} bytes at {a:#x} in {part} that a {} of {} reads differ from what \
                     went up in {differing} bytes, in {} runs (bytes under {RUN_GAP} apart are one run), the first {}; at \
                     +{first:#x}: went up {}, there now {}; the ask was {len:#x} bytes at {address:#x}; {}",
                    crate::frame::current(),
                    sent.number,
                    queue_words(sent.queue),
                    if sent.held { ", a part held behind a wait and released" } else { "" },
                    b - a,
                    asker.0,
                    program_words(asker.1),
                    runs.len() + more as usize,
                    places.join(", "),
                    hex(went),
                    hex(&now),
                    match id {
                        Some(id) => format!("followed as range {id}"),
                        None => format!("not followed ({FOLLOW_MOST} are)"),
                    },
                );
            }
        }
    }
}

/// A host queue's name for the check's lines.
#[cfg(feature = "diagnostics")]
fn queue_words(queue: usize) -> &'static str {
    if queue == usize::MAX { "unknown" } else { crate::queues::name(queue) }
}

/// The diagnostics report's lines of the check ([`CHECKED`], [`READS`],
/// [`SETTLED`]), per frame.
#[cfg(feature = "diagnostics")]
pub(crate) fn report(frames: f64) {
    if !check_on() {
        return;
    }
    let [flips, bytes, pages, own] = CHECKED.each_ref().map(|c| c.swap(0, Ordering::Relaxed) as f64 / frames);
    tracing::debug!(
        "the fed graphics heap's check per frame: {flips:.2} flips checked, {bytes:.0} bytes of title memory differing \
         from what went up, in {pages:.1} pages of 4 KiB, {own:.0} of the bytes in the card's own ranges"
    );
    let r = READS.each_ref().map(|c| c.swap(0, Ordering::Relaxed) as f64 / frames);
    let mut by = std::mem::take(&mut *READS_BY.lock().unwrap_or_else(|e| e.into_inner()));
    by.sort_unstable_by_key(|&(_, (ranges, _))| std::cmp::Reverse(ranges));
    let (named, rest) = by.split_at(by.len().min(reads::READERS_SAID));
    let mut readers: Vec<String> = named
        .iter()
        .map(|&(((who, program), part, queue, held, late), (ranges, bytes))| {
            format!(
                "a {who} of {} in {part}, {} queue{}{}: {ranges} ({bytes} bytes)",
                program_words(program),
                queue_words(queue),
                if held { ", released parts" } else { "" },
                if late { ", submitted after a flip since their recording" } else { "" },
            )
        })
        .collect();
    if !rest.is_empty() {
        readers.push(format!(
            "{} other readers: {} ({} bytes)",
            rest.len(),
            rest.iter().map(|(_, (n, _))| n).sum::<u64>(),
            rest.iter().map(|(_, (_, b))| b).sum::<u64>()
        ));
    }
    tracing::debug!(
        "the fed graphics heap's reads at lists' submissions per frame: {:.1} ranges ({:.2} MB) of binds compared with \
         what went up, {:.2} differing ({:.1} bytes), {:.2} of them in the transient pool; not compared: {:.1} asks with \
         no size, {:.1} of what the card writes or of a whole copy, {:.1} wider than {} bytes, {:.2} ranges cut for the \
         card's own memory, {:.2} not readable; differing since the last line, by reader (ranges, not per frame): [{}]; \
         said in full since the start {} (at most {} apart ones of each part between two lines)",
        r[reads::RANGES],
        r[reads::BYTES] / 1e6,
        r[reads::DIFFER],
        r[reads::DIFFER_BYTES],
        r[reads::DIFFER_TRANSIENT],
        r[reads::NO_SIZE],
        r[reads::KIND],
        r[reads::WIDE],
        reads::WIDEST,
        r[reads::OWN],
        r[reads::UNREAD],
        readers.join(", "),
        READS_SAID.lock().unwrap_or_else(|e| e.into_inner()).0.len(),
        reads::SAID_MOST,
    );
    READS_SAID.lock().unwrap_or_else(|e| e.into_inner()).1.clear();
    let settled = std::mem::take(&mut *SETTLED.lock().unwrap_or_else(|e| e.into_inner()));
    let settled: Vec<String> = settled
        .iter()
        .map(|&((part, late, held), n)| {
            format!(
                "{part}, lists submitted {}{}: before their flights landed {}/{}, after and before the next flip {}/{}, by \
                 flip {FOLLOW_FLIPS} {}/{}, not stated {}",
                if late { "after a flip since their recording" } else { "in the frame they were recorded in" },
                if held { ", released parts" } else { "" },
                n[0],
                n[1],
                n[2],
                n[3],
                n[4],
                n[5],
                n[6],
            )
        })
        .collect();
    tracing::debug!(
        "the fed graphics heap's differing ranges settled since the last line (ranges, not per frame), by the first \
         announcement after the submission that covered the first byte of their first run of differing bytes, the \
         same/other bytes as title memory held there at the submission: [{}]; {} differing ranges not followed",
        settled.join("; "),
        UNFOLLOWED.swap(0, Ordering::Relaxed),
    );
}

/// For the frame line, when the heap is fed: per frame, the copies queued
/// and their megabytes by [`Event`], the ranges refused and dropped, and
/// the microseconds announcements held the feed's lock. (What the copy
/// queue was sent, and the submissions put behind it: `crate::host`
/// `copy_line`.)
pub(crate) fn line(frames: f64) {
    let c: [u64; 2 * EVENTS + 6] = std::array::from_fn(|i| COUNTS[i].swap(0, Ordering::Relaxed));
    if !made() {
        return;
    }
    let n = |v: u64| v as f64 / frames;
    let mb = |v: u64| v as f64 / 1e6 / frames;
    let e = |event: Event| (n(c[2 * event as usize]), mb(c[2 * event as usize + 1]));
    let [w, f, r, k, t, m, p, i, l] = [
        Event::WriteBack,
        Event::Flip,
        Event::TransientRelease,
        Event::TransientKick,
        Event::TransientRetired,
        Event::Material,
        Event::RecordPool,
        Event::InstanceLists,
        Event::Layer,
    ]
    .map(e);
    tracing::debug!(
        "the fed graphics heap per frame: copies queued (MB) at cache write-backs {:.1} ({:.2}), the frame heaps' flip \
         {:.1} ({:.2}), transient releases {:.1} ({:.2}), transient kicks {:.1} ({:.2}), retired transient pages still held at an \
         enqueue {:.1} ({:.2}), the material constants {:.1} \
         ({:.2}), the record pool {:.1} ({:.2}), views' instance lists {:.1} ({:.2}), writes of ours {:.1} ({:.2}); ranges refused in the card's own \
         memory {:.2} ({:.3} MB), dropped before \
         the card buffer was made {:.2} ({:.3} MB); the feed's lock held by announcements {:.0} microseconds; reads of \
         title memory that faulted {:.2}",
        w.0,
        w.1,
        f.0,
        f.1,
        r.0,
        r.1,
        k.0,
        k.1,
        t.0,
        t.1,
        m.0,
        m.1,
        p.0,
        p.1,
        i.0,
        i.1,
        l.0,
        l.1,
        n(c[REFUSED]),
        mb(c[REFUSED + 1]),
        n(c[DROPPED]),
        mb(c[DROPPED + 1]),
        n(c[HELD_US]),
        n(c[FAULTED]),
    );
    lie_line(frames);
}

/// How the copies of the sends since the last line lie in the card buffer
/// ([`lie`]): sends, their copies; of the copies, sorted by where they go
/// in their send and each held against the furthest byte those before it
/// reach, those that begin before it, at it (and of these, those whose
/// upload piece also begins where that copy's ends), within [`LIE_NEAR`]
/// bytes behind it and those bytes, within [`LIE_CLOSE`] and those bytes,
/// and further.
static LIE: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];
const LIE_NEAR: u64 = 64;
const LIE_CLOSE: u64 = 4096;

/// Counts how the copies of one send lie in the card buffer ([`LIE`]), for
/// what fewer and larger copies could be: copies that touch are one copy
/// if their upload pieces touch as well; copies with a gap between are one
/// only by a copy that writes the gap too.
fn lie(queued: &[Queued]) {
    let mut order: Vec<&Queued> = queued.iter().collect();
    order.sort_unstable_by_key(|q| q.at);
    let mut counts = [0u64; 10];
    (counts[0], counts[1]) = (1, order.len() as u64);
    // The copy before that reaches furthest.
    let mut reach: Option<&Queued> = None;
    for q in order {
        if let Some(r) = reach {
            let end = r.at + r.len;
            match q.at.checked_sub(end) {
                None => counts[2] += 1,
                Some(0) => {
                    counts[3] += 1;
                    counts[4] += u64::from(q.buffer == r.buffer && q.offset == r.offset + r.len);
                }
                Some(gap) if gap <= LIE_NEAR => (counts[5], counts[6]) = (counts[5] + 1, counts[6] + gap),
                Some(gap) if gap <= LIE_CLOSE => (counts[7], counts[8]) = (counts[7] + 1, counts[8] + gap),
                Some(_) => counts[9] += 1,
            }
            if q.at + q.len <= end {
                continue;
            }
        }
        reach = Some(q);
    }
    for (sum, n) in LIE.iter().zip(counts) {
        sum.fetch_add(n, Ordering::Relaxed);
    }
}

/// Behind [`line`], where sends were counted ([`lie`]).
fn lie_line(frames: f64) {
    let c = LIE.each_ref().map(|c| c.swap(0, Ordering::Relaxed) as f64 / frames);
    if c[0] == 0.0 {
        return;
    }
    tracing::info!(
        "the fed graphics heap's copies by where they lie (LARP_CARD_TIMES), per frame: {:.1} sends of {:.1} copies; sorted by where they go in their send, each against the furthest byte those before it reach: {:.1} begin          before it, {:.1} at it ({:.1} of them with their upload pieces touching too), {:.1} within {LIE_NEAR} bytes          behind it ({:.0} bytes between), {:.1} within {LIE_CLOSE} ({:.1} KB between), {:.1} further; the first of          each send and those further make {:.1} blocks",
        c[0],
        c[1],
        c[2],
        c[3],
        c[4],
        c[5],
        c[6],
        c[7],
        c[8] / 1e3,
        c[9],
        c[0] + c[9],
    );
}

/// Whether copies wait for a submission ([`send`]).
pub(crate) fn queued() -> bool {
    QUEUED.load(Ordering::Acquire)
}

/// Whether `take_for_send()` coalesces nearby CPU-owned fed-heap writes into
/// contiguous staging blocks (`LARP_COPY_COALESCE_OPT`, default ON; `=0` opt-out).
#[inline]
pub(crate) fn copy_coalesce_opt_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("LARP_COPY_COALESCE_OPT").is_none_or(|v| v != "0"))
}

/// Maximum byte gap bridged between two CPU-owned fed-heap writes during
/// `LARP_COPY_COALESCE_OPT=1` (`LARP_COPY_COALESCE_GAP`, default `1024`).
#[inline]
fn copy_coalesce_gap() -> u64 {
    static GAP: OnceLock<u64> = OnceLock::new();
    *GAP.get_or_init(|| {
        std::env::var("LARP_COPY_COALESCE_GAP")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(1024)
    })
}

const MAX_COALESCE_CLUSTER: u64 = 64 << 10;

static COALESCE_IN: AtomicU64 = AtomicU64::new(0);
static COALESCE_OUT: AtomicU64 = AtomicU64::new(0);

/// Returns and resets `(raw_copies_in, coalesced_copies_out)` for `PREP_PROFILE_DETAIL`.
#[allow(dead_code)]
pub(crate) fn take_coalesce_counts() -> (u64, u64) {
    (
        COALESCE_IN.swap(0, Ordering::Relaxed),
        COALESCE_OUT.swap(0, Ordering::Relaxed),
    )
}

/// Returns `true` if `[from, to)` overlaps any sorted disjoint range in `cards_own`.
#[inline]
fn overlaps_cards_own(cards_own: &[(usize, usize)], from: usize, to: usize) -> bool {
    if from >= to || cards_own.is_empty() {
        return false;
    }
    let idx = cards_own.partition_point(|&(_, b)| b <= from);
    cards_own.get(idx).is_some_and(|&(a, _)| a < to)
}

/// Groups sorted span indices into coalesced clusters `(ord_start, ord_end, lo, hi)`
/// inside caller-provided scratch buffers (`order`, `clusters`) where consecutive
/// gaps `<= max_gap` are bridged ONLY when zero bytes of the gap overlap `cards_own`,
/// total cluster size stays `<= max_cluster`, and staging amplification stays bounded
/// (`merged_len <= 2 * sum_orig_len + 256`).
fn plan_coalesced_clusters_into(
    spans: &[(u64, u64)],
    heap_start: usize,
    cards_own: &[(usize, usize)],
    max_gap: u64,
    max_cluster: u64,
    order: &mut Vec<usize>,
    clusters: &mut Vec<(usize, usize, u64, u64)>,
) {
    let n = spans.len();
    order.clear();
    order.extend(0..n);
    order.sort_unstable_by_key(|&i| (spans[i].0, spans[i].1));
    clusters.clear();
    let mut i = 0;
    while i < n {
        let (lo, mut hi) = spans[order[i]];
        let mut orig_sum = hi.saturating_sub(lo);
        let start_i = i;
        i += 1;
        while i < n {
            let (nlo, nhi) = spans[order[i]];
            let new_hi = hi.max(nhi);
            let new_len = new_hi.saturating_sub(lo);
            // The cap ends a cluster only between spans apart: overlapping
            // copies stay in one cluster (one read of the bytes as they are
            // now), so no two clusters overlap and their order is free.
            if new_len > max_cluster && nlo >= hi {
                break;
            }
            let next_orig = orig_sum.saturating_add(nhi.saturating_sub(nlo));
            if nlo <= hi {
                hi = new_hi;
                orig_sum = next_orig;
                i += 1;
            } else {
                let gap = nlo - hi;
                if gap <= max_gap && new_len <= next_orig.saturating_mul(2).saturating_add(256) {
                    let gap_from = heap_start.saturating_add(hi as usize);
                    let gap_to = heap_start.saturating_add(nlo as usize);
                    if !overlaps_cards_own(cards_own, gap_from, gap_to) {
                        hi = new_hi;
                        orig_sum = next_orig;
                        i += 1;
                        continue;
                    }
                }
                break;
            }
        }
        clusters.push((start_i, i, lo, hi));
    }
}

#[derive(Default)]
struct CoalesceScratch {
    spans: Vec<(u64, u64)>,
    order: Vec<usize>,
    clusters: Vec<(usize, usize, u64, u64)>,
    slots: Vec<Option<Queued>>,
    fallback: Vec<usize>,
}

thread_local! {
    static COALESCE_SCRATCH: std::cell::RefCell<CoalesceScratch> = Default::default();
}

// A lane owns its own staging pool. With only those pools populated,
// every attempted cluster allocation in the feed would fail. In that
// case emit the original pieces in sequence order. This preserves every
// dependency between overlapping writes, including partial overlaps.
// The normal host planner still handles barriers and covered copies.
fn lane_pieces_only(staging: &Staging) -> bool {
    !staging.has_arenas() && lane_pieces_enabled()
}

fn lane_pieces_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("LARP_HEAP_LANE_PIECES").is_some_and(|v| v == "1")
    })
}

/// A cut between submissions on the idle copy worker. Do not coalesce
/// from live memory between submissions. Only drain immutable lane
/// snapshots. The initial heap fill and any exceptional feed entries
/// always run through the ordinary submission first.
pub(crate) fn idle_cut(number: u64) -> Option<(Vec<Queued>, ID3D12Resource)> {
    if !queued() || !lanes_on() || prestage::enabled() {
        return None;
    }
    let feed = FEED.try_lock().ok()?;
    if !feed.queued.is_empty() || !feed.in_flight.is_empty() || feed.direct.is_some() {
        return None;
    }
    let buffer = feed.heap.as_ref()?.shadow.buffer.clone();
    // Same sequence boundary as take_for_send. A concurrent append that
    // missed the boundary leaves QUEUED set for the next cut.
    let mut queued = Vec::new();
    QUEUED.store(false, Ordering::Release);
    drain_lanes(&mut queued, number, None);
    drop(feed);
    if queued.is_empty() {
        return None;
    }
    queued.sort_unstable_by_key(|q| q.seq);
    Some((queued, buffer))
}


/// Drains queued fed-heap copies for submission `number` so `Host::submit`
/// can batch them with disjoint `small_send` copies in one `copy_send` call.
pub(crate) fn take_for_send(number: u64) -> Option<(Vec<Queued>, ID3D12Resource)> {
    let (queued, buffer) = {
        let mut feed = feed();
        while !feed.in_flight.is_empty() {
            feed = IN_FLIGHT_DONE.wait(feed).unwrap_or_else(|e| e.into_inner());
        }
        QUEUED.store(false, Ordering::Release);
        let mut raw_queued = std::mem::take(&mut feed.queued);
        // Unconditionally release every original queued entry's staging arena
        // wait count so replaced entries never pin Upload heaps.
        for q in &raw_queued {
            feed.staging.taken(q.arena, number);
        }
        if prestage::enabled() && lanes_on() && feed.direct.is_none() {
            let heap = feed.heap.as_ref()?;
            let (heap_start, buffer) = (heap.start, heap.shadow.buffer.clone());
            let queued = prestage::finish(raw_queued, number, heap_start, &feed.cards_own);
            drop(feed);
            if queued.is_empty() {
                return None;
            }
            if crate::cardzones::times() {
                lie(&queued);
            }
            return Some((queued, buffer));
        }
        let lanes = drain_lanes(&mut raw_queued, number, None);
        if crate::host::fed_packed_cuts() {
            // ordered_send resolves aliases by sequence before issuing any
            // commands. Keep the source arenas together until that pass.
            if raw_queued.is_empty() {
                return None;
            }
            let buffer = feed.heap.as_ref()?.shadow.buffer.clone();
            drop(feed);
            if crate::cardzones::times() {
                lie(&raw_queued);
            }
            return Some((raw_queued, buffer));
        }
        static STITCH: OnceLock<bool> = OnceLock::new();
        if lanes && raw_queued.len() > 1
            && *STITCH.get_or_init(|| std::env::var_os("LARP_HEAP_STITCH").is_some_and(|v| v == "1"))
            && !feed.staging.has_arenas() && !final_writes::enabled()
            && copy_coalesce_opt_enabled()
        {
            // With no feed arenas the cluster planner cannot allocate any
            // merged copies. The lanes already retired their staging cuts.
            // Finish the immutable snapshot outside the producer lock.
            let buffer = feed.heap.as_ref()?.shadow.buffer.clone();
            drop(feed);
            let input = raw_queued.len();
            let zone = larp_tracy::zone!("fed heap: stitch lane uploads");
            let dense = stitch::order(&mut raw_queued, |q| q.seq);
            raw_queued.dedup_by(|next, prev| {
                if prev.at.checked_add(prev.len) == Some(next.at)
                    && prev.offset.checked_add(prev.len) == Some(next.offset)
                    && prev.arena == next.arena && prev.buffer == next.buffer
                    && let Some(len) = prev.len.checked_add(next.len)
                {
                    prev.len = len;
                    true
                } else {
                    false
                }
            });
            let output = raw_queued.len();
            COALESCE_IN.fetch_add(input as u64, Ordering::Relaxed);
            COALESCE_OUT.fetch_add(output as u64, Ordering::Relaxed);
            if input >= 64 {
                zone.text(format_args!("in={input} out={output} dense={dense}"));
            }
            drop(zone);
            if crate::cardzones::times() {
                lie(&raw_queued);
            }
            return Some((raw_queued, buffer));
        }
        if lanes {
            raw_queued.sort_by_key(|q| q.seq);
        }
        let (heap_start, buffer) = match feed.heap.as_ref() {
            Some(heap) => (heap.start, heap.shadow.buffer.clone()),
            None => return None,
        };
        let raw_len = raw_queued.len() as u64;
        if raw_len >= 128 && final_writes::enabled() {
            // Arena retirement is already attached to this cut. The sweep
            // only needs immutable staged bytes, so release the producer lock.
            drop(feed);
            let zone = larp_tracy::zone!("fed heap: resolve final writes");
            let before: u64 = raw_queued.iter().map(|q| q.len).sum();
            let queued = final_writes::resolve(raw_queued);
            let after: u64 = queued.iter().map(|q| q.len).sum();
            zone.text(format_args!("in={raw_len} out={} removed={}", queued.len(), before - after));
            COALESCE_IN.fetch_add(raw_len, Ordering::Relaxed);
            COALESCE_OUT.fetch_add(queued.len() as u64, Ordering::Relaxed);
            drop(zone);
            if crate::cardzones::times() {
                lie(&queued);
            }
            return Some((queued, buffer));
        }
        let coalesce = raw_len > 1 && copy_coalesce_opt_enabled();
        let queued = if coalesce && lanes && lane_pieces_only(&feed.staging) {
            let _zone = larp_tracy::zone!("fed heap: retain ordered lane pieces", "input={raw_len}");
            COALESCE_IN.fetch_add(raw_len, Ordering::Relaxed);
            COALESCE_OUT.fetch_add(raw_len, Ordering::Relaxed);
            raw_queued
        } else if coalesce {
            COALESCE_SCRATCH.with_borrow_mut(|scratch| {
                let CoalesceScratch { spans, order, clusters, slots, fallback } = scratch;
                spans.clear();
                spans.extend(raw_queued.iter().map(|q| (q.at, q.at.saturating_add(q.len))));
                plan_coalesced_clusters_into(
                    spans,
                    heap_start,
                    &feed.cards_own,
                    copy_coalesce_gap(),
                    MAX_COALESCE_CLUSTER,
                    order,
                    clusters,
                );
                slots.extend(raw_queued.into_iter().map(Some));
                let mut merged = Vec::with_capacity(clusters.len());
                let mut no_made: Option<Made> = None;
                for &(start, end, lo, hi) in clusters.iter() {
                    let members = &order[start..end];
                    if let [only] = members {
                        merged.extend(slots[*only].take());
                        continue;
                    }
                    let len = hi - lo;
                    if let Ok(Piece { buffer: sbuf, offset, data, arena }) =
                        feed.staging.cut_from(len, &mut no_made)
                    {
                        let from = heap_start + lo as usize;
                        let byte_len = len as usize;
                        #[cfg(feature = "diagnostics")]
                        if let Some(model) = &mut feed.model {
                            let beside = &mut model[lo as usize..hi as usize];
                            take(from, beside.as_mut_ptr(), byte_len);
                            // SAFETY: `data` is mapped upload memory of `byte_len` bytes.
                            unsafe { std::ptr::copy_nonoverlapping(beside.as_ptr(), data, byte_len) };
                        } else {
                            take(from, data, byte_len);
                        }
                        #[cfg(not(feature = "diagnostics"))]
                        take(from, data, byte_len);
                        feed.staging.taken(arena, number);
                        merged.push(Queued { buffer: sbuf, offset, arena, at: lo, len, seq: 0 });
                    } else {
                        // Preserve the recorded write order when a cluster
                        // has overlapping copies and no room to merge them.
                        fallback.clear();
                        fallback.extend_from_slice(members);
                        fallback.sort_unstable_by_key(|&i| slots[i].as_ref().map_or(0, |q| q.seq));
                        merged.extend(fallback.iter().filter_map(|&i| slots[i].take()));
                    }
                }
                slots.clear();
                COALESCE_IN.fetch_add(raw_len, Ordering::Relaxed);
                COALESCE_OUT.fetch_add(merged.len() as u64, Ordering::Relaxed);
                merged
            })
        } else {
            COALESCE_IN.fetch_add(raw_len, Ordering::Relaxed);
            COALESCE_OUT.fetch_add(raw_len, Ordering::Relaxed);
            raw_queued
        };
        (queued, buffer)
    };
    if queued.is_empty() {
        return None;
    }
    if crate::cardzones::times() {
        lie(&queued);
    }
    Some((queued, buffer))
}


/// Ahead of host submission `number`'s lists: every copy queued so far goes
/// to the copy queue (`Host::copy_send`), in the order queued, the staging
/// pieces taken by `number`. The submission's queue goes behind them where
/// its lists are sent (`Host::behind_copies`).
pub(crate) fn send(host: &crate::host::Host, number: u64) {
    let (queued, buffer) = if prestage::enabled() && lanes_on() && !DIRECT.load(Ordering::Acquire) {
        let Some(batch) = take_for_send(number) else { return };
        batch
    } else {
        let mut feed = feed();
        while !feed.in_flight.is_empty() {
            feed = IN_FLIGHT_DONE.wait(feed).unwrap_or_else(|e| e.into_inner());
        }
        QUEUED.store(false, Ordering::Release);
        let mut queued = std::mem::take(&mut feed.queued);
        for q in &queued {
            feed.staging.taken(q.arena, number);
        }
        if drain_lanes(&mut queued, number, None) {
            queued.sort_by_key(|q| q.seq);
        }
        let Some(heap) = &feed.heap else { return };
        let buffer = heap.shadow.buffer.clone();
        drop(feed);
        if queued.is_empty() {
            return;
        }
        if crate::cardzones::times() {
            lie(&queued);
        }
        (queued, buffer)
    };
    let copies: Vec<CopyUp> = queued
        .iter()
        .map(|q| CopyUp {
            class: CopyClass::Heap,
            to: buffer.clone(),
            from: q.buffer.clone(),
            offset: q.offset,
            at: q.at,
            len: q.len,
            upload_lease: None,
        })
        .collect();
    host.copy_send(number, &copies);
    // A buffer of its own is kept until this submission has finished (its
    // queue ran behind the copy); an arena's piece by its arena.
    for q in queued {
        if q.arena.is_none() {
            crate::host::retire(q.buffer);
        }
    }
}


#[cfg(test)]
thread_local! {
    static ETW_P56_OPT_OVERRIDE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn with_etw_p56_opt<T>(enabled: bool, f: impl FnOnce() -> T) -> T {
    ETW_P56_OPT_OVERRIDE.with(|cell| {
        let prev = cell.replace(Some(enabled));
        let out = f();
        cell.set(prev);
        out
    })
}

/// Runtime toggle for `snipe-etw-p56` CPU optimizations (`LARP_ETW_P56_OPT`, default ON).
#[inline]
pub const fn etw_p56_opt_enabled() -> bool {
    true
}
