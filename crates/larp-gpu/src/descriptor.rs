//! Descriptor heaps: zeroed memory, with handles that are plain addresses
//! (CPU and GPU alike, as on the console).
//!
//! Descriptor sizes: views 32 bytes and samplers 16, the size of RDNA 2's
//! image and sampler descriptors, so a title that copies descriptors itself
//! moves whole ones. Render target and depth views are ours alone; 128 bytes
//! leaves room for whatever stride a title assumes.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use crate::object::{self, DESCRIPTOR_HEAP, E_INVALIDARG, HRESULT, Iid, Object, Table, This, guid};
use crate::resource::{Memory, PAGEABLE_IIDS};

pub(crate) mod host;
#[cfg(test)]
mod read_tests;
pub(crate) mod stage;


/// Runtime A/B gate for `descriptor.rs` 0.1%-low lock/contention/hash
/// optimizations (`LARP_CORE_DESC_LOW01_OPT=1` default ON;
/// `0`/`false`/`off`/`no` restores legacy mutex/1-way behavior).
#[inline]
pub(crate) const fn core_desc_low01_opt() -> bool {
    true
}

/// Offline translation as on a host whose view heap ends in the null slot
/// `null_slot`: the translator gets the two clamps the game sets from its
/// heap (`host::probe_view_limit`), the heap's null slot and the end of the
/// title's slots.
pub fn translate_as_host(null_slot: u32) {
    larp_shader::emit::set_view_heap_limit(null_slot);
    larp_shader::emit::set_view_title_limit(host::title_end(null_slot.saturating_add(1)));
}

const HEAP_IIDS: [Iid; 4] = [
    guid(
        0x8efb471d,
        0x616c,
        0x4f49,
        [0x90, 0xf7, 0x12, 0x7b, 0xb7, 0x63, 0xfa, 0x51],
    ),
    PAGEABLE_IIDS[0],
    PAGEABLE_IIDS[1],
    PAGEABLE_IIDS[2],
];

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeapDesc {
    kind: u32,
    count: u32,
    flags: u32,
    nodes: u32,
}

/// Newer titles (the title) pass the description followed by
/// memory of their own for the descriptors: an address and its size in
/// bytes, or a null address to have the heap allocate (inferred from the
/// title's call sites; older titles pass the plain description).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct Placement {
    address: u64,
    size: u64,
}

#[repr(C)]
pub(crate) struct Heap {
    object: Object,
    desc: HeapDesc,
    /// The first descriptor: in `memory`, or in the title's own memory.
    pub(crate) start: u64,
    memory: Option<Memory>,
    /// Shader-visible view and sampler heaps get a host heap with the same
    /// descriptor order when a draw first uses them (decision 0007, step
    /// 3); slots written before wait in `pending`.
    host: std::sync::OnceLock<Option<std::sync::Arc<host::HostHeap>>>,
    pending: std::sync::Mutex<Vec<u32>>,
}

pub(crate) fn heap<'a>(this: This) -> &'a Heap {
    // SAFETY: called from descriptor heap methods only.
    unsafe { &*this.cast::<Heap>() }
}

impl Heap {
    /// Whether this is a sampler heap.
    pub(crate) fn samplers(&self) -> bool {
        self.desc.kind == SAMPLERS
    }

    /// The host heap, made on first use from what the title wrote so far.
    /// Made late because a host view heap the size of the title's
    /// costs over 100 MB of commit, which its boot needs for its page pool.
    pub(crate) fn host(&self) -> Option<&host::HostHeap> {
        if let Some(h) = self.host.get() {
            return h.as_deref();
        }
        if self.desc.flags & SHADER_VISIBLE == 0 || !matches!(self.desc.kind, VIEWS_KIND | SAMPLERS)
        {
            return None;
        }
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        // A recorder can take the fast path as soon as the OnceLock is
        // initialized. Publish only after replaying the queued writes.
        self.host
            .get_or_init(|| {
                let step = u64::from(increment(self.desc.kind)?);
                let h = host::HostHeap::new(self.samplers(), self.desc.count)?;
                for i in pending.drain(..) {
                    h.mirror(i, self.start + u64::from(i) * step, false);
                }
                Some(std::sync::Arc::new(h))
            })
            .as_deref()
    }

    /// The same published heap, owned through a background mirror job.
    pub(crate) fn shared_host(&self) -> Option<std::sync::Arc<host::HostHeap>> {
        self.host.get()?.clone()
    }

    /// The handle of descriptor `index` of this heap.
    pub(crate) fn handle(&self, index: u32) -> Option<u64> {
        let step = u64::from(increment(self.desc.kind)?);
        (index < self.desc.count).then(|| self.start + u64::from(index) * step)
    }

    /// The descriptor index of `handle` in this heap, if it lies in it.
    #[inline]
    pub(crate) fn index(&self, handle: u64) -> Option<u32> {
        let shift = increment_shift(self.desc.kind)?;
        let at = handle.checked_sub(self.start)?;
        let index = at >> shift;
        (index < u64::from(self.desc.count)).then_some(index as u32)
    }

    /// The handle past this heap's last descriptor (its start for a kind
    /// with no step, where [`Heap::index`] finds none). A handle at or past
    /// the start lies in the heap exactly when it is below this: for
    /// integers, floor((handle - start) / step) < count is
    /// handle - start < step * count. A run of handles from one that lies in
    /// the heap is so tested with no division.
    pub(crate) fn end(&self) -> u64 {
        increment(self.desc.kind).map_or(self.start, |step| self.start + u64::from(step) * u64::from(self.desc.count))
    }
}

const VIEWS_KIND: u32 = 0;
const SAMPLERS: u32 = 1;
const SHADER_VISIBLE: u32 = 1;

#[cfg(test)]
pub(crate) fn test_view_heap() -> Box<Heap> {
    Box::new(Heap { object: Object::new(&FUNCTIONS),
        desc: HeapDesc { kind: VIEWS_KIND, count: 32, flags: SHADER_VISIBLE, nodes: 0 },
        start: 0, memory: None, host: Default::default(), pending: Default::default() })
}

/// Shader-visible heaps by address range, for mirroring descriptor writes:
/// start, end, heap. Changed when a heap is made or dropped, and held by
/// [`release_dynamic`] over its use of one.
static SHADER_HEAPS: std::sync::RwLock<Vec<(u64, u64, usize)>> = std::sync::RwLock::new(Vec::new());

/// [`SHADER_HEAPS`] as of its last change, for [`shader_slot`]: every
/// recording thread asks at every descriptor the title writes, and a lock's
/// count, even one only read, is a line of memory they pass between them. A
/// list is published whole and stays for the run (a reader may be in it):
/// one for each heap made or dropped, a few a run. A reader in an older
/// list may find a heap dropped since, where the lock had the drop wait for
/// it: only for a descriptor the title writes into a heap it is releasing,
/// whose callers used the heap past the lock as well.
static SHADER_HEAPS_READ: std::sync::atomic::AtomicPtr<Vec<(u64, u64, usize)>> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// Changes [`SHADER_HEAPS`] by `f` and publishes it.
fn shader_heaps_change(f: impl FnOnce(&mut Vec<(u64, u64, usize)>)) {
    let mut heaps = SHADER_HEAPS.write().unwrap_or_else(|e| e.into_inner());
    f(&mut heaps);
    let read = Box::leak(Box::new(heaps.clone()));
    SHADER_HEAPS_READ.store(read, std::sync::atomic::Ordering::Release);
}

/// The shader-visible heap holding `handle`, and the descriptor's index.
fn shader_slot<'a>(handle: u64) -> Option<(&'a Heap, u32)> {
    // SAFETY: null, or a list published for the run.
    let heaps = unsafe { SHADER_HEAPS_READ.load(std::sync::atomic::Ordering::Acquire).as_ref() }?;
    let &(_, _, at) = heaps
        .iter()
        .find(|&&(start, end, _)| (start..end).contains(&handle))?;
    // SAFETY: a heap is in the list until it is dropped, and the title
    // writes no descriptor into a heap it is releasing ([`SHADER_HEAPS_READ`]).
    let heap = unsafe { &*(at as *const Heap) };
    Some((heap, heap.index(handle)?))
}

/// Makes the host descriptor for what the title wrote at `handle`, if it
/// is in a shader-visible heap.
#[inline]
const fn desc_placed_fast_opt_enabled() -> bool {
    true
}

fn mirror_heap(heap: &Heap, index: u32, handle: u64, by: host::By) {
    // The host heap is there (it is published once, after the writes that
    // waited were replayed, [`Heap::host`]): nothing waits, and the lock
    // over the waiting writes is not taken.
    if let Some(host) = heap.host.get() {
        if let Some(host) = host {
            host.mirror_by(index, handle, by);
        }
        return;
    }
    let mut pending = heap.pending.lock().unwrap_or_else(|e| e.into_inner());
    match heap.host.get() {
        None => pending.push(index),
        Some(host) => {
            drop(pending);
            if let Some(host) = host {
                host.mirror_by(index, handle, by);
            }
        }
    }
}

fn mirror(handle: u64, by: host::By) {
    let Some((heap, index)) = shader_slot(handle) else {
        return;
    };
    mirror_heap(heap, index, handle, by);
}

/// Makes the host slot for the record at `handle` now, inside a
/// submission's drain (`crate::texevents`: after the copy of what it shows
/// is submitted, or once a slot held on what it showed may show it, or its
/// hold ended), or, on the thread that does it, as `crate::slotfree` gives
/// a freed slot back to the title's pool
/// (`crate::texevents::slot_returning`: its record names no view, and the
/// slot is made null).
pub(crate) fn mirror_now(handle: u64) {
    mirror(handle, host::By::Drain);
}

pub(crate) fn mirror_returning(handle: u64) {
    mirror(handle, host::By::Return);
}

/// Batched version of [`mirror_now`] for `Host::texture_drain`: loads
/// `SHADER_HEAPS_READ` once and caches the last `(start, end, heap, shift)`
/// across consecutive handles so repeated mirrors into the same shader-visible
/// heap avoid per-handle atomic loads, slice scans, and divisions.
pub(crate) fn mirror_many(handles: &[u64]) {
    if handles.is_empty() {
        return;
    }
    // SAFETY: null, or a list published for the run.
    let Some(heaps) = (unsafe { SHADER_HEAPS_READ.load(std::sync::atomic::Ordering::Acquire).as_ref() }) else {
        return;
    };
    static SKIP_DECODE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let skip_decode = *SKIP_DECODE.get_or_init(|| {
        std::env::var_os("LARP_MIP_MIRROR_SKIP_DECODE").is_some_and(|value| value == "1")
    });
    let mut cached: Option<(u64, u64, &Heap, u32)> = None;
    for &handle in handles {
        let (heap, index) = if let Some((start, end, h, shift)) = cached
            && handle >= start
            && handle < end
        {
            let idx = (handle - start) >> shift;
            if idx < u64::from(h.desc.count) {
                (h, idx as u32)
            } else {
                continue;
            }
        } else {
            let Some(&(start, end, at)) = heaps.iter().find(|&&(s, e, _)| handle >= s && handle < e) else {
                continue;
            };
            // SAFETY: registered heap is live while in `SHADER_HEAPS_READ`.
            let h = unsafe { &*(at as *const Heap) };
            let Some(shift) = increment_shift(h.desc.kind) else { continue };
            cached = Some((start, end, h, shift));
            let idx = (handle - start) >> shift;
            if idx < u64::from(h.desc.count) {
                (h, idx as u32)
            } else {
                continue;
            }
        };
        if skip_decode && let Some(Some(host)) = heap.host.get() {
            host.mirror_drained(index, handle);
        } else {
            mirror_heap(heap, index, handle, host::By::Drain);
        }
    }
}

/// Batched version of [`remake`] for `Host::mips_send`: loads `SHADER_HEAPS_READ`
/// once and caches the last `(start, end, heap, shift)` across consecutive handles.
pub(crate) fn remake_many(handles: &[u64], by: host::By) {
    if handles.is_empty() {
        return;
    }
    // SAFETY: null, or a list published for the run.
    let Some(heaps) = (unsafe { SHADER_HEAPS_READ.load(std::sync::atomic::Ordering::Acquire).as_ref() }) else {
        return;
    };
    let mut cached: Option<(u64, u64, &Heap, u32)> = None;
    for &handle in handles {
        let (heap, index) = if let Some((start, end, h, shift)) = cached
            && handle >= start
            && handle < end
        {
            let idx = (handle - start) >> shift;
            if idx < u64::from(h.desc.count) {
                (h, idx as u32)
            } else {
                continue;
            }
        } else {
            let Some(&(start, end, at)) = heaps.iter().find(|&&(s, e, _)| handle >= s && handle < e) else {
                continue;
            };
            // SAFETY: registered heap is live while in `SHADER_HEAPS_READ`.
            let h = unsafe { &*(at as *const Heap) };
            let Some(shift) = increment_shift(h.desc.kind) else { continue };
            cached = Some((start, end, h, shift));
            let idx = (handle - start) >> shift;
            if idx < u64::from(h.desc.count) {
                (h, idx as u32)
            } else {
                continue;
            }
        };
        if let Some(Some(host)) = heap.host.get() {
            host.remake(index, handle, by);
        }
    }
}

/// The title is about to give the view slot at `handle` back to its pool
/// of single views (`desc_view_pool_free`), which has not run yet: what the
/// slot showed of the texture registry is over (`crate::texevents`
/// `slot_freed`), told before the free because the pool gives the slot to
/// the next view made on any thread.
pub fn view_slot_freeing(handle: u64) {
    crate::texevents::slot_freed(handle);
}

/// The title gave the view slot at `handle` back to its pool of single
/// views (`desc_view_pool_free`), with no device call, and the first word
/// of the slot's record, where our tag is, was cleared for it
/// (`crate::slotfree`, which holds the slot back from the pool and lets the
/// title's function store the free list's link there later). The record
/// names no view from there on ([`view`]), and this is the only word of
/// it: what keeps, from pass to pass, what a slot
/// holding a buffer view reads (`crate::draw`'s pass over the buffer views
/// shaders pick by index) is told the slot changed.
pub fn view_slot_freed(handle: u64) {
    // When `slotfree` is active, freed view slots (including buffer views)
    // keep their host descriptors and stride entries until in-flight GPU work
    // completes; `view_slot_returning` clears them right before the slot goes
    // back to the title's pool.
    if crate::slotfree::active() {
        return;
    }
    if let Some((heap, index)) = shader_slot(handle)
        && let Some(Some(host)) = heap.host.get()
    {
        host.buffer_slot_freed(index);
    }
}

pub(crate) const RETURN_GROUP: usize = 16;

/// slotfree's defer wrote a zero tag and no owner can write this slot
/// until its push. As in read_record, reject even an unrelated writer on
/// this stripe, but never park while holding multiple maker locks.
fn still_freed(handle: u64) -> bool {
    use std::sync::atomic::{Ordering, fence};
    let stripe = stripe(handle);
    let before = stripe.writes.load(Ordering::Acquire);
    if !before.is_multiple_of(STRIPE_DONE) || read_words::<1>(handle) != [0] {
        return false;
    }
    fence(Ordering::Acquire);
    stripe.writes.load(Ordering::Relaxed) == before
}

/// Batch only exact slots in one published view heap.
pub(crate) fn return_finished(slots: &[u64], held: Option<u16>) -> bool {
    if slots.is_empty() || slots.len() > RETURN_GROUP {
        return false;
    }
    let Some((heap, _)) = shader_slot(slots[0]) else { return false };
    let Some(Some(host)) = heap.host.get() else { return false };
    let mut indices = [0; RETURN_GROUP];
    for (&handle, index) in slots.iter().zip(&mut indices) {
        let Some(i) = heap.index(handle) else { return false };
        if heap.handle(i) != Some(handle) {
            return false;
        }
        *index = i;
    }
    host.return_finished(slots, &indices[..slots.len()], held)
}

/// `crate::slotfree` is about to give the view slot at `handle` back to
/// the title's pool: a host slot that still holds a host resource is made
/// from its record, which names no view (null), and lets the resource go.
/// The lists that could pick the slot by an index have run by then, which
/// is all the slot held the resource for, and no view is written in it
/// until the pool has it again. A slot that showed a texture of
/// `crate::texevents`' registry was made so just before
/// (`crate::texevents::slot_returning`); this is for every other: without
/// it a slot that showed a texture object held it until the pool handed the
/// slot out again. The title releases every render-size target at a change
/// of its settings and makes the new ones while the old slots still wait
/// here, so in other slots, and the old targets' memory stayed.
pub(crate) fn view_slot_returning(handle: u64) {
    if let Some((heap, index)) = shader_slot(handle)
        && let Some(Some(host)) = heap.host.get()
        // A registered buffer already needs clearing. Only other slots
        // need the resource check under the slot mutex.
        && (host.is_buffer_slot(index) || host.keeps(index) || host.has_stride(index))
    {
        host.mirror_by(index, handle, self::host::By::Return);
    }
}

/// Makes the host slot for the record at `handle` again, whatever it was
/// made from (`crate::rt`: a structure view whose top level was built
/// since; a submission's drain: a slot that shows a loaded handle whose
/// levels it sent), as `by` makes it.
pub(crate) fn remake(handle: u64, by: host::By) {
    let Some((heap, index)) = shader_slot(handle) else {
        return;
    };
    if let Some(Some(host)) = heap.host.get() {
        host.remake(index, handle, by);
    }
}

/// The title address of the top level that the structure view at `handle`
/// names, if a shader-visible heap holds one there.
pub(crate) fn structure_view_at(handle: u64) -> Option<u64> {
    shader_slot(handle)?;
    view(handle).as_ref().and_then(structure_address)
}

/// Resolves `structure_view_at(h)` for a batch of `(handle, expected_tlas)` pairs
/// (`crate::rt::heap_structures`), pushing any stale handle into `stale`.
/// Loads `SHADER_HEAPS_READ` once, caches the last matched heap range, and
/// memoizes `(i, generation) -> Option<u64>` across the batch.
pub(crate) fn structure_views_stale_batch(entries: &[(u64, u64)], stale: &mut Vec<u64>) {
    if entries.is_empty() {
        return;
    }
    if !crate::tablefill::etw_desc_opt_enabled() {
        for &(h, t) in entries {
            if structure_view_at(h) != Some(t) {
                stale.push(h);
            }
        }
        return;
    }
    // SAFETY: null, or a list published for the run.
    let Some(heaps) = (unsafe { SHADER_HEAPS_READ.load(std::sync::atomic::Ordering::Acquire).as_ref() }) else {
        stale.extend(entries.iter().map(|&(h, _)| h));
        return;
    };
    let mut last_start = 0u64;
    let mut last_end = 0u64;
    // 4-entry direct-mapped cache: `(i, generation, state, addr)` where
    // `state`: 0 = empty, 1 = None, 2 = Some(addr).
    let mut slot_cache = [(0u32, 0u32, 0u8, 0u64); 4];
    for &(h, expected) in entries {
        if h == 0 {
            stale.push(h);
            continue;
        }
        if h < last_start || h >= last_end {
            let Some(&(s, e, _)) = heaps.iter().find(|&&(start, end, _)| (start..end).contains(&h)) else {
                stale.push(h);
                continue;
            };
            last_start = s;
            last_end = e;
        }
        let [tag, i, generation] = read_record::<3>(h);
        if tag != VIEW_TAG || (generation >> KIND_SHIFT) != 0 {
            stale.push(h);
            continue;
        }
        let cidx = (i as usize) & 3;
        let cached = slot_cache[cidx];
        let actual = if cached.2 != 0 && cached.0 == i && cached.1 == generation {
            (cached.2 == 2).then_some(cached.3)
        } else {
            let resolved = {
                let views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
                views
                    .list
                    .get(i as usize)
                    .and_then(|(view, current)| (*current == generation).then(|| structure_address(view)).flatten())
            };
            slot_cache[cidx] = match resolved {
                Some(addr) => (i, generation, 2, addr),
                None => (i, generation, 1, 0),
            };
            resolved
        };
        if actual != Some(expected) {
            stale.push(h);
        }
    }
}

/// Batched counterpart of `handles.into_iter().partition(|&h| structure_view_at(h) == Some(dest))`
/// for `crate::rt::Remake`.
pub(crate) fn structure_views_partition_batch(handles: Vec<u64>, dest: u64) -> (Vec<u64>, Vec<u64>) {
    if !crate::tablefill::etw_desc_opt_enabled() {
        return handles.into_iter().partition(|&h| structure_view_at(h) == Some(dest));
    }
    let mut now = Vec::new();
    let mut stale = Vec::new();
    if handles.is_empty() {
        return (now, stale);
    }
    // SAFETY: null, or a list published for the run.
    let Some(heaps) = (unsafe { SHADER_HEAPS_READ.load(std::sync::atomic::Ordering::Acquire).as_ref() }) else {
        return (now, handles);
    };
    let mut last_start = 0u64;
    let mut last_end = 0u64;
    let mut slot_cache = [(0u32, 0u32, 0u8, 0u64); 4];
    for h in handles {
        if h == 0 {
            stale.push(h);
            continue;
        }
        if h < last_start || h >= last_end {
            let Some(&(s, e, _)) = heaps.iter().find(|&&(start, end, _)| (start..end).contains(&h)) else {
                stale.push(h);
                continue;
            };
            last_start = s;
            last_end = e;
        }
        let [tag, i, generation] = read_record::<3>(h);
        if tag != VIEW_TAG || (generation >> KIND_SHIFT) != 0 {
            stale.push(h);
            continue;
        }
        let cidx = (i as usize) & 3;
        let cached = slot_cache[cidx];
        let actual = if cached.2 != 0 && cached.0 == i && cached.1 == generation {
            (cached.2 == 2).then_some(cached.3)
        } else {
            let resolved = {
                let views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
                views
                    .list
                    .get(i as usize)
                    .and_then(|(view, current)| (*current == generation).then(|| structure_address(view)).flatten())
            };
            slot_cache[cidx] = match resolved {
                Some(addr) => (i, generation, 2, addr),
                None => (i, generation, 1, 0),
            };
            resolved
        };
        if actual == Some(dest) {
            now.push(h);
        } else {
            stale.push(h);
        }
    }
    (now, stale)
}

/// The title address of the top level a structure view (a shader view of
/// dimension 11, `D3D12_SRV_DIMENSION_RAYTRACING_ACCELERATION_STRUCTURE`)
/// names: description words 4 and 5.
pub(crate) fn structure_address(view: &View) -> Option<u64> {
    match view {
        View::Shader(_, Some(d)) if d[1] == 11 => Some(u64::from(d[4]) | u64::from(d[5]) << 32),
        _ => None,
    }
}

/// Makes the host slot behind `handle` null if it shows `texture`, a
/// texture whose memory the title released, at the end of the slot's
/// linger (`crate::texevents::lingered`), and the linger is still over
/// (`host::HostHeap::unmake_shown`). True if it did.
pub(crate) fn unmake_shown(handle: u64, texture: &windows::Win32::Graphics::Direct3D12::ID3D12Resource) -> bool {
    let Some((heap, index)) = shader_slot(handle) else {
        return false;
    };
    match heap.host.get() {
        Some(Some(host)) => host.unmake_shown(index, handle, texture),
        _ => false,
    }
}

/// Gives back dynamic slots of the host heap behind the title heap at
/// `heap`, if that heap still exists.
pub(crate) fn release_dynamic(heap: usize, first: u32, n: u32) {
    let heaps = SHADER_HEAPS.read().unwrap_or_else(|e| e.into_inner());
    if heaps.iter().any(|&(_, _, h)| h == heap)
        // SAFETY: registered heaps are live (removed when dropped).
        && let Some(Some(host)) = unsafe { &*(heap as *const Heap) }.host.get()
    {
        host.release(first, n);
    }
}

impl Drop for Heap {
    fn drop(&mut self) {
        let at = std::ptr::from_ref::<Heap>(self) as usize;
        shader_heaps_change(|heaps| heaps.retain(|&(_, _, h)| h != at));
        // Both caches are keyed by the HostHeap's address, which a later
        // Box<Heap> may reuse. Drop them before this heap's fields go.
        if let Some(Some(host)) = self.host.get() {
            crate::draw::forget_heap(host);
            crate::memory::forget_heap(host);
        }
    }
}

/// Log2 of bytes per descriptor, by heap type (views 32, samplers 16,
/// render targets 128, depth 128).
#[inline]
fn increment_shift(kind: u32) -> Option<u32> {
    [5, 4, 7, 7].get(kind as usize).copied()
}

/// Bytes per descriptor, by heap type (views, samplers, render targets,
/// depth).
fn increment(kind: u32) -> Option<u32> {
    increment_shift(kind).map(|s| 1u32 << s)
}

/// Device method.
pub(crate) extern "system" fn increment_size(_: This, kind: u32) -> u32 {
    increment(kind).unwrap_or(0)
}

/// What our render target views hold: the resource and the view
/// description, turned into a host view when a command uses them.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct RtvRecord {
    tag: u32,
    described: u32,
    pub(crate) resource: This,
    desc: [u32; 6],
}
// SAFETY: plain words; `resource` is a title object's address, never
// followed through the record itself (a draw state keeps the records of
// the targets it set, and spare states are shared between threads).
unsafe impl Send for RtvRecord {}
const RTV_TAG: u32 = u32::from_le_bytes(*b"vRTV");
const _: () = assert!(size_of::<RtvRecord>() <= 112);

impl RtvRecord {
    /// The view description in the host's type (the same layout).
    pub(crate) fn desc(
        &self,
    ) -> Option<windows::Win32::Graphics::Direct3D12::D3D12_RENDER_TARGET_VIEW_DESC> {
        const TEXTURE_2D: u32 = 4;
        self.host_desc(TEXTURE_2D)
    }

    /// The depth view description in the host's type (the same layout).
    pub(crate) fn depth_desc(
        &self,
    ) -> Option<windows::Win32::Graphics::Direct3D12::D3D12_DEPTH_STENCIL_VIEW_DESC> {
        const TEXTURE_2D: u32 = 3;
        self.host_desc(TEXTURE_2D)
    }

    /// The description words as a host type, the format as the host has it.
    /// Without one, a typeless host copy gets a 2D view (`dimension`) in
    /// the title's format, which the host needs spelled out.
    fn host_desc<T>(&self, dimension: u32) -> Option<T> {
        assert!(size_of::<T>() <= size_of::<[u32; 6]>());
        let mut words = if self.described != 0 {
            self.desc
        } else {
            [
                crate::resource::view_format(self.resource)?,
                dimension,
                0,
                0,
                0,
                0,
            ]
        };
        // A target or depth view: of a target, in its stand-in format.
        words[0] = crate::resource::target_format(crate::resource::pc_format(words[0]));
        // SAFETY: both host view descriptions are 24 bytes in this layout.
        Some(unsafe { (&raw const words).cast::<T>().read_unaligned() })
    }
}

/// Device method: records the view at `handle` (descriptor memory).
pub(crate) extern "system" fn create_rtv(
    _: This,
    resource: This,
    desc: *const [u32; 6],
    handle: u64,
) {
    if handle == 0 {
        return;
    }
    // SAFETY: the title passes a description or null.
    let described = unsafe { desc.as_ref() };
    let record = RtvRecord {
        tag: RTV_TAG,
        described: u32::from(described.is_some()),
        resource,
        desc: described.copied().unwrap_or_default(),
    };
    // SAFETY: the handle is a descriptor slot, at least 112 bytes.
    unsafe { (handle as *mut RtvRecord).write_unaligned(record) };
}

/// Device method: a depth view, recorded as render target views are.
pub(crate) extern "system" fn create_dsv(
    this: This,
    resource: This,
    desc: *const [u32; 6],
    handle: u64,
) {
    create_rtv(this, resource, desc, handle);
    if handle != 0 {
        // SAFETY: just written by `create_rtv`.
        unsafe { (handle as *mut u32).write_unaligned(DSV_TAG) };
    }
}
const DSV_TAG: u32 = u32::from_le_bytes(*b"vDSV");

/// A shader view or sampler as the title described it (descriptions in the
/// host's layout, kept as words), for the host to build its own from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum View {
    /// Constant buffer: GPU address and size.
    Constant(u64, u32),
    /// Shader resource: resource, description (none: the resource's own).
    Shader(usize, Option<[u32; 10]>),
    /// Unordered access: resource, counter resource, description.
    Unordered(usize, usize, Option<[u32; 10]>),
    Sampler([u32; 13]),
    /// The console's own sampler description: flags, filters per axis,
    /// addressing, LOD and anisotropy settings, border color, then
    /// console-only tuning words.
    ConsoleSampler([u32; 27]),
    /// A view of memory without a resource object: whether it is unordered
    /// access, the resource description, then the view's (the plain one
    /// followed by the memory address and console fields).
    Placed(bool, [u32; 14], [u32; 16]),
}

impl View {
    /// Whether the view reads buffer memory (constant buffers, buffer views
    /// of resources or of memory): such views get host slots only for
    /// draws. So does an unordered-access view of a texture the title
    /// placed, which gets no host view on any path (`host::make`).
    pub(crate) fn is_buffer(&self) -> bool {
        const BUFFER: u32 = 1;
        match self {
            // A shader view of a texture the title placed has its host
            // texture whenever its record is there: the registry's
            // (`crate::texevents`), or the texture of the object at its
            // memory (`host::placed_texture`), whose bytes come at that
            // object's statements or from the card. Its slot is made at
            // the write.
            View::Placed(unordered, resource, _) => *unordered || resource[0] == BUFFER,
            View::Constant(..) => true,
            View::Shader(r, _) | View::Unordered(r, _, _) => {
                crate::resource::buffer_bytes(*r as This).is_some()
            }
            View::Sampler(_) | View::ConsoleSampler(_) => false,
        }
    }
}

/// Every distinct view in use; a descriptor holds a tag, an index into it
/// and the entry's generation, which survive titles copying descriptors as
/// bytes. A view of a resource lives as long as the resource: when the
/// title releases it, its entries are freed for reuse under a new
/// generation, so descriptors (and host slots made from them) naming the
/// old one go stale instead of naming whatever is made at the same address
/// next.
///
/// Views without a resource object have nothing that releases them, and a
/// title copies descriptors as bytes, so nothing says when the last
/// descriptor naming an entry is gone: such entries were kept for the run.
/// The title writes some 14,000 constant buffer views a frame,
/// each at the address its constants have that frame: 2,450,139 entries
/// after four minutes of play, 1,047 MB with the index, and 11,000 more
/// every second. So the two kinds that carry an address are not
/// entries any more: their records name them whole ([`constant_words`],
/// [`placed_words`]), and the table holds only what is bounded: views of
/// resource objects (freed with the resource), samplers (as many as there
/// are sampler states), and the shapes of placed views (their descriptions
/// without the address: as many as the title has kinds of textures and
/// sizes of buffers, however often it moves them).
/// Fast non-cryptographic 64-bit hasher for `Views::index` and `Views::by_resource`
/// (avoids O(log N) `BTreeMap` pointer chasing and SipHash overhead under `VIEWS`).
#[derive(Default)]
struct ViewHasher(u64);

impl std::hash::Hasher for ViewHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for chunk in &mut chunks {
            let w = u64::from_ne_bytes(chunk.try_into().unwrap());
            self.write_u64(w);
        }
        let rem = chunks.remainder();
        if !rem.is_empty() {
            let mut tail = [0u8; 8];
            tail[..rem.len()].copy_from_slice(rem);
            self.write_u64(u64::from_ne_bytes(tail));
        }
    }

    #[inline]
    fn write_u64(&mut self, x: u64) {
        let h = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = h ^ (h >> 29);
    }

    #[inline]
    fn write_usize(&mut self, x: usize) {
        self.write_u64(x as u64);
    }

    #[inline]
    fn write_u32(&mut self, x: u32) {
        self.write_u64(u64::from(x));
    }

    #[inline]
    fn write_u8(&mut self, x: u8) {
        self.write_u64(u64::from(x));
    }
}

type FastMap<K, V> = std::collections::HashMap<K, V, std::hash::BuildHasherDefault<ViewHasher>>;

/// Lock-free paged mirror of `Views::list` for zero-lock `view_at` reads.
/// Writers hold `VIEWS` and serialize per-slot updates via a 64-bit seqlock
/// (`seq` odd while writing, even when quiescent). All payload words are
/// `AtomicU64` (`Relaxed`) bracketed by `Acquire`/`Release` fences so
/// concurrent readers are 100% safe and data-race-free without `unsafe`.
const VIEW_PAGE: usize = 1 << 10;
const VIEW_MAX_PAGES: usize = 4096;

const SLOT_TAG_EMPTY: u32 = 0;
const SLOT_TAG_CONSTANT: u32 = 1;
const SLOT_TAG_SHADER_NONE: u32 = 2;
const SLOT_TAG_SHADER_SOME: u32 = 3;
const SLOT_TAG_UNORDERED_NONE: u32 = 4;
const SLOT_TAG_UNORDERED_SOME: u32 = 5;
const SLOT_TAG_SAMPLER: u32 = 6;
const SLOT_TAG_CONSOLE_SAMPLER: u32 = 7;
const SLOT_TAG_PLACED_SRV: u32 = 8;
const SLOT_TAG_PLACED_UAV: u32 = 9;

#[inline]
fn pack_u32s(lo: u32, hi: u32) -> u64 {
    u64::from(lo) | (u64::from(hi) << 32)
}

#[inline]
fn store_u32_slice(dst: &[std::sync::atomic::AtomicU64], src: &[u32]) {
    use std::sync::atomic::Ordering::Relaxed;
    let mut k = 0;
    while k * 2 + 1 < src.len() {
        dst[k].store(pack_u32s(src[k * 2], src[k * 2 + 1]), Relaxed);
        k += 1;
    }
    if k * 2 < src.len() {
        dst[k].store(u64::from(src[k * 2]), Relaxed);
    }
}

#[inline]
fn load_u32_array<const N: usize>(src: &[std::sync::atomic::AtomicU64]) -> [u32; N] {
    use std::sync::atomic::Ordering::Relaxed;
    let mut out = [0u32; N];
    let mut k = 0;
    while k * 2 + 1 < N {
        let w = src[k].load(Relaxed);
        out[k * 2] = w as u32;
        out[k * 2 + 1] = (w >> 32) as u32;
        k += 1;
    }
    if k * 2 < N {
        out[k * 2] = src[k].load(Relaxed) as u32;
    }
    out
}

struct ViewSlot {
    seq: std::sync::atomic::AtomicU64,
    /// Low 32 bits: generation; high 32 bits: `SLOT_TAG_*`.
    meta: std::sync::atomic::AtomicU64,
    words: [std::sync::atomic::AtomicU64; 15],
}

impl ViewSlot {
    fn new() -> Self {
        Self {
            seq: std::sync::atomic::AtomicU64::new(0),
            meta: std::sync::atomic::AtomicU64::new(0),
            words: std::array::from_fn(|_| std::sync::atomic::AtomicU64::new(0)),
        }
    }

    fn write(&self, generation: u32, view: &View) {
        use std::sync::atomic::{Ordering, fence};
        let s = self.seq.load(Ordering::Relaxed);
        self.seq.store(s.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        let tag = match view {
            View::Constant(address, size) => {
                self.words[0].store(*address, Ordering::Relaxed);
                self.words[1].store(u64::from(*size), Ordering::Relaxed);
                SLOT_TAG_CONSTANT
            }
            View::Shader(r, None) => {
                self.words[0].store(*r as u64, Ordering::Relaxed);
                SLOT_TAG_SHADER_NONE
            }
            View::Shader(r, Some(desc)) => {
                self.words[0].store(*r as u64, Ordering::Relaxed);
                store_u32_slice(&self.words[1..6], desc);
                SLOT_TAG_SHADER_SOME
            }
            View::Unordered(r, counter, None) => {
                self.words[0].store(*r as u64, Ordering::Relaxed);
                self.words[1].store(*counter as u64, Ordering::Relaxed);
                SLOT_TAG_UNORDERED_NONE
            }
            View::Unordered(r, counter, Some(desc)) => {
                self.words[0].store(*r as u64, Ordering::Relaxed);
                self.words[1].store(*counter as u64, Ordering::Relaxed);
                store_u32_slice(&self.words[2..7], desc);
                SLOT_TAG_UNORDERED_SOME
            }
            View::Sampler(desc) => {
                store_u32_slice(&self.words[0..7], desc);
                SLOT_TAG_SAMPLER
            }
            View::ConsoleSampler(desc) => {
                store_u32_slice(&self.words[0..14], desc);
                SLOT_TAG_CONSOLE_SAMPLER
            }
            View::Placed(unordered, resource, desc) => {
                store_u32_slice(&self.words[0..7], resource);
                store_u32_slice(&self.words[7..15], desc);
                if *unordered { SLOT_TAG_PLACED_UAV } else { SLOT_TAG_PLACED_SRV }
            }
        };
        self.meta.store(pack_u32s(generation, tag), Ordering::Relaxed);
        self.seq.store(s.wrapping_add(2), Ordering::Release);
    }

    fn invalidate(&self, new_generation: u32) {
        use std::sync::atomic::{Ordering, fence};
        let s = self.seq.load(Ordering::Relaxed);
        self.seq.store(s.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        self.meta.store(pack_u32s(new_generation, SLOT_TAG_EMPTY), Ordering::Relaxed);
        self.seq.store(s.wrapping_add(2), Ordering::Release);
    }

    #[inline]
    fn read(&self, generation: u32) -> Option<View> {
        use std::sync::atomic::{Ordering, fence};
        loop {
            let s1 = self.seq.load(Ordering::Acquire);
            if s1 & 1 != 0 {
                std::hint::spin_loop();
                continue;
            }
            let meta = self.meta.load(Ordering::Relaxed);
            let current_gen = meta as u32;
            let tag = (meta >> 32) as u32;
            let decoded = if current_gen == generation {
                match tag {
                    SLOT_TAG_CONSTANT => Some(View::Constant(
                        self.words[0].load(Ordering::Relaxed),
                        self.words[1].load(Ordering::Relaxed) as u32,
                    )),
                    SLOT_TAG_SHADER_NONE => Some(View::Shader(self.words[0].load(Ordering::Relaxed) as usize, None)),
                    SLOT_TAG_SHADER_SOME => Some(View::Shader(
                        self.words[0].load(Ordering::Relaxed) as usize,
                        Some(load_u32_array::<10>(&self.words[1..6])),
                    )),
                    SLOT_TAG_UNORDERED_NONE => Some(View::Unordered(
                        self.words[0].load(Ordering::Relaxed) as usize,
                        self.words[1].load(Ordering::Relaxed) as usize,
                        None,
                    )),
                    SLOT_TAG_UNORDERED_SOME => Some(View::Unordered(
                        self.words[0].load(Ordering::Relaxed) as usize,
                        self.words[1].load(Ordering::Relaxed) as usize,
                        Some(load_u32_array::<10>(&self.words[2..7])),
                    )),
                    SLOT_TAG_SAMPLER => Some(View::Sampler(load_u32_array::<13>(&self.words[0..7]))),
                    SLOT_TAG_CONSOLE_SAMPLER => Some(View::ConsoleSampler(load_u32_array::<27>(&self.words[0..14]))),
                    SLOT_TAG_PLACED_SRV => Some(View::Placed(
                        false,
                        load_u32_array::<14>(&self.words[0..7]),
                        load_u32_array::<16>(&self.words[7..15]),
                    )),
                    SLOT_TAG_PLACED_UAV => Some(View::Placed(
                        true,
                        load_u32_array::<14>(&self.words[0..7]),
                        load_u32_array::<16>(&self.words[7..15]),
                    )),
                    _ => None,
                }
            } else {
                None
            };
            fence(Ordering::Acquire);
            if self.seq.load(Ordering::Relaxed) == s1 {
                return decoded;
            }
            std::hint::spin_loop();
        }
    }
}

static VIEW_PAGES: [std::sync::OnceLock<Box<[ViewSlot]>>; VIEW_MAX_PAGES] =
    [const { std::sync::OnceLock::new() }; VIEW_MAX_PAGES];

fn view_slot_write(i: u32, generation: u32, view: &View) {
    let idx = i as usize;
    let Some(page_cell) = VIEW_PAGES.get(idx / VIEW_PAGE) else {
        return;
    };
    let page = page_cell.get_or_init(|| (0..VIEW_PAGE).map(|_| ViewSlot::new()).collect());
    page[idx % VIEW_PAGE].write(generation, view);
}

fn view_slot_invalidate(i: u32, new_generation: u32) {
    let idx = i as usize;
    if let Some(page) = VIEW_PAGES.get(idx / VIEW_PAGE).and_then(|c| c.get()) {
        page[idx % VIEW_PAGE].invalidate(new_generation);
    }
}

#[inline]
fn view_slot_read(i: u32, generation: u32) -> Option<View> {
    let idx = i as usize;
    let page = VIEW_PAGES.get(idx / VIEW_PAGE)?.get()?;
    page[idx % VIEW_PAGE].read(generation)
}

struct Views {
    /// Each entry's view and generation.
    list: Vec<(View, u32)>,
    index: FastMap<View, u32>,
    /// Entries naming each resource.
    by_resource: FastMap<usize, Vec<u32>>,
    free: Vec<u32>,
    /// Table entries of views with no resource, oldest first
    /// ([`Views::entry`]). A placed view that no longer fits in a record
    /// becomes one of these, and nothing else ever frees it.
    ownerless: std::collections::VecDeque<(u32, u32)>,
    /// Reusable scratch buffer for `forget()` so `ENDED` lock is not held across `stage::forgot`.
    forgotten_scratch: Vec<(u32, u32)>,
}

static VIEWS: std::sync::LazyLock<std::sync::Mutex<Views>> = std::sync::LazyLock::new(|| {
    std::sync::Mutex::new(Views {
        list: Vec::new(),
        index: FastMap::default(),
        by_resource: FastMap::default(),
        free: Vec::new(),
        ownerless: std::collections::VecDeque::new(),
        forgotten_scratch: Vec::new(),
    })
});

/// Number of placed-view shapes registered in [`SHAPE_PAGES`] / [`SHAPE_INDEX`].
/// Decoupled from [`VIEWS`] so shape registration never contends with resource views.
static SHAPE_COUNT: std::sync::Mutex<usize> = std::sync::Mutex::new(0);
#[cfg(feature = "diagnostics")]
static SHAPE_COUNT_ATOMIC: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const VIEW_TAG: u32 = u32::from_le_bytes(*b"vVIE");

/// A record is the tag and two words, `i` and `generation` (the host keeps
/// them as one 64-bit key per slot). The top two bits of `generation` say
/// what the other 62 bits are: 0, entry `i` of the table at that
/// generation; [`CONSTANT`], a constant buffer view, whole; [`PLACED`], a
/// view of placed memory: its address and the number of its shape; [`MIP`],
/// a view of a mip handle (`crate::mips`): the handle's generation and
/// index ([`crate::mips::RECORD_BITS`], in the place of the address) and
/// the number of its shape.
const KIND_SHIFT: u32 = 30;
/// Table generations stay below the kind bits (and above 0).
const GENERATIONS: u32 = (1 << KIND_SHIFT) - 1;
const CONSTANT: u32 = 1;
const PLACED: u32 = 2;
const MIP: u32 = 3;
/// Bits of a constant buffer view's address in its record: any address a
/// program can have. The 15 bits above them are its size.
const CONSTANT_ADDRESS_BITS: u32 = 47;
/// Bits of a placed view's address in its record: placed memory is title
/// memory, which lies below 1 TiB. The 22 bits above them number its shape.
const PLACED_ADDRESS_BITS: u32 = 40;
const SHAPES: usize = 1 << (62 - PLACED_ADDRESS_BITS);

/// A view of placed memory without its address: whether it is unordered
/// access, the resource description, and the view's words but the two that
/// hold the address (10 and 11).
type Shape = (bool, [u32; 14], [u32; 14]);

/// The shapes by number, in pages made as the numbers reach them. A shape
/// is written once, under [`VIEWS`]' lock, before any record names its
/// number, and stays: a record's shape is read with no lock ([`shape_at`]).
static SHAPE_PAGES: [std::sync::OnceLock<Box<[std::sync::OnceLock<Shape>]>>; SHAPES / SHAPE_PAGE] =
    [const { std::sync::OnceLock::new() }; SHAPES / SHAPE_PAGE];
const SHAPE_PAGE: usize = 1 << 10;

/// The shape numbered `n`.
fn shape_at(n: usize) -> Option<&'static Shape> {
    SHAPE_PAGES.get(n / SHAPE_PAGE)?.get()?.get(n % SHAPE_PAGE)?.get()
}

/// The shapes' numbers by their words' hash ([`shape_hash`]), read with no
/// lock: at the place a hash begins and the places after it, a shape's
/// number and one; 0 ends the search. A place is stored once, under
/// [`VIEWS`]' lock, after its shape is in its page. Twice as many places as
/// shapes, so a search ends. (The shapes are as many as the title has sizes
/// of buffers bound by address, hundreds of thousands in a session, and a
/// thread's own list holds few of them: what it does not hold is found
/// here, without the lock every recording thread would wait for.)
static SHAPE_INDEX: [std::sync::atomic::AtomicU32; SHAPES * 2] =
    [const { std::sync::atomic::AtomicU32::new(0) }; SHAPES * 2];

/// A shape's hash: its low bits place it in a thread's [`SHAPE_NUMBERS`],
/// its high bits in [`SHAPE_INDEX`].
fn shape_hash(shape: &Shape) -> u64 {
    let mut h = u64::from(shape.0);
    for &word in shape.1.iter().chain(&shape.2) {
        h = (h ^ u64::from(word)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= h >> 29;
    }
    h
}

/// The number of `shape`, whose hash is `h`, from [`SHAPE_INDEX`]; the
/// place for its number if it has none.
fn shape_indexed(shape: &Shape, h: u64) -> Result<u32, usize> {
    const _: () = assert!((SHAPES * 2).is_power_of_two());
    let mut at = (h >> (64 - (SHAPES * 2).trailing_zeros())) as usize;
    loop {
        match SHAPE_INDEX[at].load(std::sync::atomic::Ordering::Acquire) {
            0 => return Err(at),
            n if shape_at(n as usize - 1) == Some(shape) => return Ok(n - 1),
            _ => at = (at + 1) % (SHAPES * 2),
        }
    }
}

/// Sets of a thread's 2-way [`SHAPE_NUMBERS`] cache (2048 sets x 2 ways = 4096 entries).
const SHAPE_NUMBERS_SETS: usize = 1 << 11;

struct ShapeSet {
    ways: [Option<(Shape, u32)>; 2],
    next_victim: u8,
}

impl ShapeSet {
    const EMPTY: Self = Self {
        ways: [None, None],
        next_victim: 0,
    };
}

/// Shapes numbered, by where the number was had: the thread's own list,
/// [`SHAPE_INDEX`], under [`VIEWS`]' lock (diagnostics builds).
#[cfg(feature = "diagnostics")]
static SHAPES_NUMBERED: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// The report's line (diagnostics builds).
#[cfg(feature = "diagnostics")]
pub(crate) fn shapes_line(frames: f64) {
    use std::sync::atomic::Ordering::Relaxed;
    let [own, indexed, locked] = [0, 1, 2].map(|i| SHAPES_NUMBERED[i].swap(0, Relaxed) as f64 / frames);
    tracing::debug!(
        "  placed views' shapes numbered per frame: {own:.0} from the thread's own list, {indexed:.0} from the index, \
         {locked:.1} under the views' lock"
    );
}

thread_local! {
    /// The numbers of the shapes the thread named last, in a 2-way set-associative
    /// cache (when `LARP_CORE_DESC_LOW01_OPT=1`, else 1-way direct-mapped): a
    /// shape's number never changes, so the title's creates of placed views mostly
    /// find it here, with no lock.
    static SHAPE_NUMBERS: std::cell::RefCell<Vec<ShapeSet>> = const { std::cell::RefCell::new(Vec::new()) };
    /// 1-entry MRU cache in front of `SHAPE_NUMBERS` (`LARP_ETW_DESC_OPT=1`)
    /// so back-to-back placed views of the same shape skip hashing altogether.
    static SHAPE_LAST: std::cell::RefCell<Option<(Shape, u32)>> = const { std::cell::RefCell::new(None) };
}

/// Fast set selection only. The two exact Shape checks still decide a hit,
/// and misses use the same full hash for the shared index on all paths.
#[inline]
fn packed_shape_set(shape: &Shape) -> usize {
    // Fold resource and view independently. Width and first element/size
    // vary together in buffer views, so give each pair a distinct factor.
    #[inline]
    fn pair(words: &[u32; 14], at: usize) -> u64 {
        u64::from(words[at]) | u64::from(words[at + 1]) << 32
    }
    let r = &shape.1;
    let d = &shape.2;
    // The last four view words and the resource padding are always zero
    // after normalization. Exact comparison includes them regardless.
    let a = (pair(r, 4) ^ pair(r, 8).rotate_left(21)).wrapping_mul(0xa076_1d64_78bd_642f);
    let b = (pair(d, 4) ^ pair(d, 8).rotate_left(23)).wrapping_mul(0xe703_7ed1_a0b4_28db);
    let c = (pair(d, 6) ^ pair(d, 2).rotate_left(31)).wrapping_mul(0x8ebc_6af0_9c88_c6e3);
    let e = (pair(r, 6) ^ pair(r, 2).rotate_left(27)).wrapping_mul(0x5899_65cc_7537_4cc3);
    let f = pair(d, 0) ^ pair(r, 10).rotate_left(19) ^ (u64::from(r[12]) << 5)
        ^ (u64::from(r[0]) << 16) ^ u64::from(shape.0);
    let mixed = a ^ b ^ c ^ e ^ f.wrapping_mul(0x1d8e_4e27_c47d_124f);
    (mixed >> (64 - SHAPE_NUMBERS_SETS.trailing_zeros())) as usize
}

#[inline]
fn packed_placed_shapes() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_PACKED_PLACED_SHAPES").is_some_and(|v| v == "1"))
}

/// The number of `shape` ([`register_shape`]): from the thread's own list
/// where it is there, else from [`SHAPE_INDEX`], and under [`SHAPE_COUNT`]'s lock
/// only for a shape that has none yet.
fn shape_number(shape: Shape) -> Option<u32> {
    #[cfg(feature = "diagnostics")]
    let had = |by: usize| SHAPES_NUMBERED[by].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if crate::tablefill::etw_desc_opt_enabled() {
        let mru = SHAPE_LAST.with_borrow(|last| match last {
            Some((s, n)) if *s == shape => Some(*n),
            _ => None,
        });
        if mru.is_some() {
            #[cfg(feature = "diagnostics")]
            had(0);
            return mru;
        }
    }
    let two_way = core_desc_low01_opt();
    let packed = two_way && packed_placed_shapes();
    let h = if packed { 0 } else { shape_hash(&shape) };
    let set_idx = if packed {
        packed_shape_set(&shape)
    } else if two_way {
        (h as usize) & (SHAPE_NUMBERS_SETS - 1)
    } else {
        (h as usize >> 1) & (SHAPE_NUMBERS_SETS - 1)
    };
    let legacy_way = (h as usize) & 1;
    let known = SHAPE_NUMBERS.with_borrow(|kept| {
        let set = kept.get(set_idx)?;
        if two_way {
            for way in &set.ways {
                if let Some((s, n)) = way
                    && *s == shape
                {
                    return Some(*n);
                }
            }
            None
        } else if let Some((s, n)) = &set.ways[legacy_way]
            && *s == shape
        {
            Some(*n)
        } else {
            None
        }
    });
    if let Some(n) = known {
        if crate::tablefill::etw_desc_opt_enabled() {
            SHAPE_LAST.with_borrow_mut(|last| *last = Some((shape, n)));
        }
        #[cfg(feature = "diagnostics")]
        had(0);
        return Some(n);
    }
    let h = if packed { shape_hash(&shape) } else { h };
    let n = match shape_indexed(&shape, h) {
        Ok(n) => {
            #[cfg(feature = "diagnostics")]
            had(1);
            n
        }
        Err(_) => {
            #[cfg(feature = "diagnostics")]
            had(2);
            register_shape(shape, h)?
        }
    };
    SHAPE_NUMBERS.with_borrow_mut(|kept| {
        if kept.is_empty() {
            kept.resize_with(SHAPE_NUMBERS_SETS, || ShapeSet::EMPTY);
        }
        let set = &mut kept[set_idx];
        if two_way {
            let slot = if set.ways[0].is_none() {
                0
            } else if set.ways[1].is_none() {
                1
            } else {
                let v = (set.next_victim & 1) as usize;
                set.next_victim = set.next_victim.wrapping_add(1);
                v
            };
            set.ways[slot] = Some((shape, n));
        } else {
            set.ways[legacy_way] = Some((shape, n));
        }
    });
    if crate::tablefill::etw_desc_opt_enabled() {
        SHAPE_LAST.with_borrow_mut(|last| *last = Some((shape, n)));
    }
    Some(n)
}

/// Views named whole in their records since the start: constant buffer
/// views, views of placed memory (for the memory line of a diagnostics
/// build; the title's recording threads name tens of thousands a frame,
/// and a count all of them write is a line of memory they pass between
/// them).
#[cfg(feature = "diagnostics")]
static NAMED_WHOLE: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// The two record words of the 62 bits `payload` of kind `kind`.
fn kind_words(kind: u32, payload: u64) -> [u32; 2] {
    [payload as u32, kind << KIND_SHIFT | (payload >> 32) as u32]
}

/// The 62 bits two record words carry beside their kind.
fn payload(i: u32, generation: u32) -> u64 {
    u64::from(generation & GENERATIONS) << 32 | u64::from(i)
}

/// The record words that name the constant buffer view of `size` bytes at
/// `address` whole; `None` if they cannot: an address past 47 bits, or a
/// size of 16 KiB or more that is no multiple of 256 or reaches 4 MiB (the
/// size has 15 bits: bytes below 16 KiB, else units of 256 bytes). Such a
/// view is a table entry.
fn constant_words(address: u64, size: u32) -> Option<[u32; 2]> {
    if address >> CONSTANT_ADDRESS_BITS != 0 {
        return None;
    }
    let code = if size < 1 << 14 {
        u64::from(size)
    } else if size.is_multiple_of(256) && size >> 8 < 1 << 14 {
        1 << 14 | u64::from(size >> 8)
    } else {
        return None;
    };
    Some(kind_words(CONSTANT, code << CONSTANT_ADDRESS_BITS | address))
}

/// The constant buffer view [`constant_words`] named.
fn constant_of(i: u32, generation: u32) -> View {
    let (address, size) = constant_range(i, generation);
    View::Constant(address, size)
}

#[inline]
fn constant_range(i: u32, generation: u32) -> (u64, u32) {
    let payload = payload(i, generation);
    let code = (payload >> CONSTANT_ADDRESS_BITS) as u32;
    let size = if code >> 14 == 0 { code } else { (code & 0x3fff) << 8 };
    (payload & ((1 << CONSTANT_ADDRESS_BITS) - 1), size)
}

/// Zeroes struct padding and unused union tail words in a placed view
/// description so uninitialized stack bytes from the title do not create
/// distinct [`Shape`] entries for identical views.
fn normalize_placed_desc(unordered: bool, desc: &[u32; 16]) -> [u32; 16] {
    let mut out = [0u32; 16];
    let used = if unordered {
        match desc[1] {
            1 => 9,  // Buffer (words 0..9; word 9 is tail padding)
            2 => 3,  // Texture1D
            3 => 5,  // Texture1DArray
            4 => 4,  // Texture2D
            5 => 6,  // Texture2DArray
            8 => 5,  // Texture3D
            _ => 10, // Unknown dimension: keep all 10 view words
        }
    } else {
        match desc[1] {
            1 => 9,  // Buffer (word 3 padding, words 4..9 fields, word 9 tail padding)
            2 => 7,  // Texture1D
            3 => 9,  // Texture1DArray
            4 => 8,  // Texture2D
            5 => 10, // Texture2DArray
            6 => 4,  // Texture2DMS
            7 => 6,  // Texture2DMSArray
            8 => 7,  // Texture3D
            9 => 7,  // TextureCube
            10 => 9, // TextureCubeArray
            11 => 6, // RaytracingAccelerationStructure
            _ => 10, // Unknown dimension: keep all 10 view words
        }
    };
    out[..used].copy_from_slice(&desc[..used]);
    if !unordered {
        // Alignment padding between Shader4ComponentMapping (offset 8) and the 8-byte-aligned union (offset 16).
        out[3] = 0;
    }
    out[10] = desc[10];
    out[11] = desc[11];
    // Words 12..16 are console-only trailing fields never read by the host layer.
    out
}

/// In-place counterpart of [`normalize_placed_desc`] avoiding a 64-byte stack
/// copy on `create_placed_srv` / `create_placed_uav`.
#[inline]
fn normalize_placed_desc_in_place(unordered: bool, desc: &mut [u32; 16]) {
    let used = if unordered {
        match desc[1] {
            1 => 9,
            2 => 3,
            3 => 5,
            4 => 4,
            5 => 6,
            8 => 5,
            _ => 10,
        }
    } else {
        match desc[1] {
            1 => 9,
            2 => 7,
            3 => 9,
            4 => 8,
            5 => 10,
            6 => 4,
            7 => 6,
            8 => 7,
            9 => 7,
            10 => 9,
            11 => 6,
            _ => 10,
        }
    };
    desc[used..10].fill(0);
    if !unordered {
        desc[3] = 0;
    }
    desc[12..16].fill(0);
}

/// A placed view's shape and its address.
fn shape_of(unordered: bool, resource: &[u32; 14], desc: &[u32; 16]) -> (Shape, u64) {
    let resource = crate::resource::placed_desc_key(resource);
    let desc = normalize_placed_desc(unordered, desc);
    normalized_shape(unordered, &resource, &desc)
}

#[inline]
fn normalized_shape(unordered: bool, resource: &[u32; 14], desc: &[u32; 16]) -> (Shape, u64) {
    let mut rest = [0u32; 14];
    rest[..10].copy_from_slice(&desc[..10]);
    rest[10..].copy_from_slice(&desc[12..]);
    (
        (unordered, *resource, rest),
        u64::from(desc[10]) | u64::from(desc[11]) << 32,
    )
}

/// The record words that name the view of placed memory at `address` with
/// shape number `shape`.
fn placed_words(shape: u32, address: u64) -> [u32; 2] {
    kind_words(PLACED, u64::from(shape) << PLACED_ADDRESS_BITS | address)
}

/// The view of placed memory [`placed_words`] named, or of a mip handle
/// [`mip_words`] named.
fn placed_of(i: u32, generation: u32) -> Option<View> {
    let payload = payload(i, generation);
    let bits = payload & ((1 << PLACED_ADDRESS_BITS) - 1);
    let address = if generation >> KIND_SHIFT == MIP { crate::mips::from_record(bits) } else { bits };
    let &(unordered, resource, rest) = shape_at((payload >> PLACED_ADDRESS_BITS) as usize)?;
    let mut desc = [0u32; 16];
    desc[..10].copy_from_slice(&rest[..10]);
    (desc[10], desc[11]) = (address as u32, (address >> 32) as u32);
    desc[12..].copy_from_slice(&rest[10..]);
    Some(View::Placed(unordered, resource, desc))
}

/// The record words that name the view of the mip handle `handle` with
/// shape number `shape`: the handle's [`crate::mips::RECORD_BITS`] bits
/// where a placed view has its address.
fn mip_words(shape: u32, handle: u64) -> [u32; 2] {
    const _: () = assert!(crate::mips::RECORD_BITS == PLACED_ADDRESS_BITS);
    kind_words(MIP, u64::from(shape) << PLACED_ADDRESS_BITS | crate::mips::to_record(handle))
}

/// How many table entries of views without a resource are kept
/// ([`Views::ownerless`]). Once the shapes of placed views are full (the
/// title makes far more of them than it has kinds of textures when their
/// padding is left as the stack held it: 4,194,304 after half an hour),
/// every placed view it writes becomes such an entry, some 15,000 a second.
/// Kept for the run they took 16.7 GB after 70 minutes and the frame time
/// doubled, which is the slowdown and the stuttering sound after long play.
/// A descriptor names the view it was written with for a frame or a few, so
/// the oldest of a million are long out of use. `LARP_OWNERLESS_VIEWS=<n>`
/// keeps `n` (0: all, as before).
fn ownerless_cap() -> usize {
    static CAP: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *CAP.get_or_init(|| {
        std::env::var("LARP_OWNERLESS_VIEWS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(1 << 20)
    })
}

/// The number of `shape`, a new one if it is not there yet; `None` when
/// the shapes are full (the view is then a table entry).
fn register_shape(shape: Shape, h: u64) -> Option<u32> {
    // When opt is disabled (A/B), preserve legacy contention on `VIEWS`.
    let _legacy_views = (!core_desc_low01_opt()).then(|| VIEWS.lock().unwrap_or_else(|e| e.into_inner()));
    let mut count = SHAPE_COUNT.lock().unwrap_or_else(|e| e.into_inner());
    // (Another thread may have numbered it since the caller looked.)
    let place = match shape_indexed(&shape, h) {
        Ok(n) => return Some(n),
        Err(place) => place,
    };
    if *count >= SHAPES {
        return None;
    }
    let at = *count;
    let page = SHAPE_PAGES[at / SHAPE_PAGE].get_or_init(|| (0..SHAPE_PAGE).map(|_| std::sync::OnceLock::new()).collect());
    let _ = page[at % SHAPE_PAGE].set(shape);
    *count += 1;
    #[cfg(feature = "diagnostics")]
    SHAPE_COUNT_ATOMIC.store(*count, std::sync::atomic::Ordering::Relaxed);
    SHAPE_INDEX[place].store(at as u32 + 1, std::sync::atomic::Ordering::Release);
    Some(at as u32)
}

impl Views {
    /// The record words of `view` as a table entry: its entry (a new or a
    /// freed one if the view is not there yet) and that entry's generation.
    fn entry(&mut self, view: View) -> [u32; 2] {
        self.entry_kept(view, ownerless_cap())
    }

    /// [`entry`](Self::entry), keeping at most `cap` entries of views
    /// without a resource (0: all).
    fn entry_kept(&mut self, view: View, cap: usize) -> [u32; 2] {
        let ownerless = view.resources() == [0, 0] && matches!(view, View::Constant(..) | View::Placed(..));
        let fresh = !self.index.contains_key(&view);
        let words = self.entry_made(&view);
        if ownerless && fresh {
            self.ownerless.push_back((words[0], words[1]));
            while cap != 0 && self.ownerless.len() > cap {
                let (i, generation) = self.ownerless.pop_front().expect("longer than cap");
                self.free_ownerless(i, generation);
            }
        }
        words
    }

    /// Frees entry `i` if it still holds the view it had at `generation`
    /// (it may have been freed and made again for another view since).
    /// A slot still naming that generation reads as no view. The host
    /// descriptor stays until the title writes the slot again: these are
    /// the oldest of a million, and a placed view is rewritten within a
    /// frame, so telling the heap pass to remake them would null a slot
    /// the title has not replaced yet.
    fn free_ownerless(&mut self, i: u32, generation: u32) {
        let Some((view, current)) = self.list.get(i as usize).cloned() else {
            return;
        };
        if current != generation || self.index.get(&view) != Some(&i) {
            return;
        }
        self.index.remove(&view);
        let new_gen = ((generation + 1) & GENERATIONS).max(1);
        self.list[i as usize].1 = new_gen;
        view_slot_invalidate(i, new_gen);
        self.free.push(i);
    }

    fn entry_made(&mut self, view: &View) -> [u32; 2] {
        let i = match self.index.get(view) {
            Some(&i) => i,
            None => {
                let (i, generation) = match self.free.pop() {
                    Some(i) => {
                        self.list[i as usize].0 = view.clone();
                        (i, self.list[i as usize].1)
                    }
                    None => {
                        self.list.push((view.clone(), 1));
                        (self.list.len() as u32 - 1, 1)
                    }
                };
                view_slot_write(i, generation, view);
                for r in view.resources().into_iter().filter(|&r| r != 0) {
                    self.by_resource.entry(r).or_default().push(i);
                }
                self.index.insert(view.clone(), i);
                i
            }
        };
        [i, self.list[i as usize].1]
    }
}

/// The two words that name `view` in a record: the view itself where its
/// kind allows ([`Views`]), else its table entry.
/// Borrowed version of [`words_for`]: avoids cloning 128-byte `View::Placed`
/// on the 99.99% inline-record fast path, cloning only on the rare `VIEWS`
/// table fallback.
fn words_for_ref<const NORMALIZED: bool>(view: &View) -> [u32; 2] {
    match view {
        View::Constant(address, size) => {
            if let Some(words) = constant_words(*address, *size) {
                #[cfg(feature = "diagnostics")]
                NAMED_WHOLE[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return words;
            }
        }
        View::Placed(unordered, resource, desc) => {
            // Only placed_record receives the canonical description directly
            // from create_placed_srv/uav. Event writers can have raw words.
            let (shape, address) = if NORMALIZED && packed_placed_shapes() {
                debug_assert_eq!(normalized_shape(*unordered, resource, desc), shape_of(*unordered, resource, desc));
                normalized_shape(*unordered, resource, desc)
            } else {
                shape_of(*unordered, resource, desc)
            };
            if crate::mips::is_handle(address)
                && let Some(shape) = shape_number(shape)
            {
                return mip_words(shape, address);
            }
            if address >> PLACED_ADDRESS_BITS == 0
                && let Some(shape) = shape_number(shape)
            {
                #[cfg(feature = "diagnostics")]
                NAMED_WHOLE[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return placed_words(shape, address);
            }
        }
        _ => {}
    }
    VIEWS.lock().unwrap_or_else(|e| e.into_inner()).entry(view.clone())
}

fn words_for(view: View) -> [u32; 2] {
    match &view {
        View::Constant(address, size) => {
            if let Some(words) = constant_words(*address, *size) {
                #[cfg(feature = "diagnostics")]
                NAMED_WHOLE[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return words;
            }
        }
        View::Placed(unordered, resource, desc) => {
            let (shape, address) = shape_of(*unordered, resource, desc);
            if crate::mips::is_handle(address)
                && let Some(shape) = shape_number(shape)
            {
                return mip_words(shape, address);
            }
            if address >> PLACED_ADDRESS_BITS == 0
                && let Some(shape) = shape_number(shape)
            {
                #[cfg(feature = "diagnostics")]
                NAMED_WHOLE[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return placed_words(shape, address);
            }
        }
        _ => {}
    }
    VIEWS.lock().unwrap_or_else(|e| e.into_inner()).entry(view)
}

/// For the memory line: the distinct views kept ([`Views`]), those of them
/// free for reuse, and the bytes the table and its index hold for them (an
/// estimate: an entry of the table, and one of the index with its share of
/// a tree node; the shapes, and the pages of their index); then the entries that are constant
/// buffer views and views of placed memory (those that did not fit a
/// record), the shapes of
/// placed views kept, and the views named whole in their records since the
/// start: constant buffer views, views of placed memory.
#[cfg(feature = "diagnostics")]
pub(crate) fn views_kept() -> [u64; 8] {
    use std::sync::atomic::Ordering::Relaxed;
    let views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
    let shapes = SHAPE_COUNT_ATOMIC.load(Relaxed);
    let each = size_of::<(View, u32)>() as u64;
    let shape = size_of::<Shape>() as u64;
    let (mut constants, mut placed) = (0, 0);
    for (view, _) in &views.list {
        match view {
            View::Constant(..) => constants += 1,
            View::Placed(..) => placed += 1,
            _ => {}
        }
    }
    [
        views.list.len() as u64,
        views.free.len() as u64,
        views.list.capacity() as u64 * each
            + views.index.len() as u64 * each * 3 / 2
            + shapes.next_multiple_of(SHAPE_PAGE) as u64 * shape
            // (The index: a page for each shape until all its pages are touched.)
            + (shapes as u64 * 4096).min(SHAPES as u64 * 8),
        constants,
        placed,
        shapes as u64,
        NAMED_WHOLE[0].load(Relaxed),
        NAMED_WHOLE[1].load(Relaxed),
    ]
}

impl View {
    /// The resource objects the view names.
    fn resources(&self) -> [usize; 2] {
        match *self {
            View::Shader(r, _) => [r, 0],
            View::Unordered(r, counter, _) => [r, counter],
            _ => [0, 0],
        }
    }

    /// The texture object the view is of, if that texture has no host copy
    /// yet (`crate::resource::host_waits`): a slot written with such a
    /// view is left null until the texture is first used.
    fn waiting_texture(&self) -> Option<usize> {
        match *self {
            View::Shader(r, _) | View::Unordered(r, _, _)
                if crate::resource::host_waits(r as This) =>
            {
                Some(r)
            }
            _ => None,
        }
    }
}

/// Title slots (their handles) written with a view of a texture object
/// that had no host copy then, by texture. A title texture gets its host
/// copy on first use (`resource.rs` `Hosted`), and the title
/// writes each texture's views into its view heap when it creates the
/// texture: making those host slots would make every host copy at once.
/// They are made when the texture is: translated shaders index the heap
/// directly, so a slot is not always made again by the draw that reads it.
/// A texture the title fills gets its copy for them when it has both a
/// statement of the title's and a slot here, whichever comes second: at the
/// view's write if the statement stands (`host::HostHeap::mirror_by`), at
/// the statement if slots wait (`crate::texevents` `feed`). With no
/// statement its slots stay null, which read the zeros its copy would hold.
static WAITING: std::sync::Mutex<std::collections::BTreeMap<usize, Vec<u64>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
/// Fast atomic indicator for `!WAITING.is_empty()` (`LARP_DESC_TEXTURE_MADE_FAST_OPT`).
static HAS_WAITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Textures given their host copy since [`make_waiting`] last ran.
static MADE_LATE: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());
static HAS_MADE_LATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Textures the title fills and has stated written whose view a slot made
/// inside a submission's drain was found to hold, with no host copy
/// ([`stated_late`]): the next submission makes their copies.
static STATED_LATE: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());
static HAS_STATED_LATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// skip `MADE_LATE`/`WAITING`/`STATED_LATE` mutex locking when no
/// descriptor slots are waiting for a late texture copy
/// (`LARP_DESC_TEXTURE_MADE_FAST_OPT`, default ON / `=0` opt-out).
#[inline(always)]
const fn desc_texture_made_fast_opt_enabled() -> bool {
    true
}

/// A slot made inside a submission's drain holds a view of `resource`, a
/// texture the title fills and has stated written, which has no host copy.
/// Made there, the copy's fill (`crate::texevents` `object_made`) would be
/// sent with the next submission, behind the lists this one sends: the slot
/// waits ([`wait_for`]) and the next submission makes the copy, then the
/// slot, then sends the fill ([`make_waiting`], `Host::object_send`).
/// So does a slot whose write found no statement and whose texture was
/// stated written before the slot was waiting: that statement found no slot
/// (`host::HostHeap::mirror_by`).
pub(crate) fn stated_late(resource: usize) {
    let mut s = STATED_LATE.lock().unwrap_or_else(|e| e.into_inner());
    s.push(resource);
    HAS_STATED_LATE.store(true, std::sync::atomic::Ordering::Release);
}

/// Whether slots wait for the host copy of texture `resource` ([`WAITING`]).
pub(crate) fn waits(resource: usize) -> bool {
    if desc_texture_made_fast_opt_enabled() && !HAS_WAITING.load(std::sync::atomic::Ordering::Acquire) {
        return false;
    }
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).get(&resource).is_some_and(|slots| !slots.is_empty())
}

/// Diagnostics, since the start: what the title's statements made.
/// Slots made at
/// the write of a shader view the title placed at an object's memory, and
/// those of them the host made no view for; host copies of textures the
/// title fills made at a view's write because the title had stated them
/// written, and such views found by a slot made inside a drain (left to
/// the next submission); host copies made at a statement because slots
/// waited for them.
#[cfg(feature = "diagnostics")]
pub(crate) static MAKINGS: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];
#[cfg(feature = "diagnostics")]
pub(crate) const PLACED_AT_WRITE: usize = 0;
#[cfg(feature = "diagnostics")]
pub(crate) const PLACED_AT_WRITE_NULL: usize = 1;
#[cfg(feature = "diagnostics")]
pub(crate) const COPY_AT_WRITE: usize = 2;
#[cfg(feature = "diagnostics")]
pub(crate) const COPY_LEFT_BY_DRAIN: usize = 3;
#[cfg(feature = "diagnostics")]
pub(crate) const COPY_AT_STATEMENT: usize = 4;

/// The report's line of [`MAKINGS`] (diagnostics builds).
#[cfg(feature = "diagnostics")]
pub(crate) fn makings_line() {
    let [placed, null, write, drain, statement] = MAKINGS.each_ref().map(|c| c.load(std::sync::atomic::Ordering::Relaxed));
    tracing::debug!(
        "texture views made at the title's statements since the start: {placed} slots made at the write of a view \
         placed at an object's memory ({null} of them null: the host made no view); host copies of textures the \
         title fills made because the title had stated them written: {write} at a view's write ({drain} more found \
         by a slot made inside a drain and left to the next submission), {statement} at the statement for slots \
         that waited"
    );
}

/// Title texture `resource` was given its host copy (called under that
/// texture's own lock: nothing else is locked here).
pub(crate) fn texture_made(resource: usize) {
    if desc_texture_made_fast_opt_enabled() && !HAS_WAITING.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let mut made = MADE_LATE.lock().unwrap_or_else(|e| e.into_inner());
    made.push(resource);
    HAS_MADE_LATE.store(true, std::sync::atomic::Ordering::Release);
}

/// The slot at `handle` was written with a view of texture `resource`,
/// which has no host copy: it waits for one.
fn wait_for(resource: usize, handle: u64) {
    /// A texture with more slots waiting than this is in use for all we
    /// know (its views are being copied about): its host copy is made.
    const MOST: usize = 64;
    let many = {
        let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
        let slots = waiting.entry(resource).or_default();
        if !slots.contains(&handle) {
            slots.push(handle);
        }
        HAS_WAITING.store(true, std::sync::atomic::Ordering::Release);
        slots.len() > MOST
    };
    if many {
        // Makes it, and notes it made.
        let _ = crate::resource::host_copy(resource as This);
    } else if !crate::resource::host_waits(resource as This) {
        // Made by another thread since the slot was looked at: that making
        // may have been taken by `make_waiting` before this slot was noted.
        texture_made(resource);
    }
}

/// Makes the host slots that waited for a texture's host copy, for the
/// textures made since the last call. Called before a submission runs, by
/// the thread that submits: a slot is read when a list runs.
pub(crate) fn make_waiting() {
    let fast = desc_texture_made_fast_opt_enabled();
    // The copies a drain left to this submission ([`stated_late`]), first:
    // each making notes its texture made, for the slots below.
    if !fast || HAS_STATED_LATE.load(std::sync::atomic::Ordering::Acquire) {
        let _zone = larp_tracy::zone!("descriptor: make textures stated late");
        let stated = {
            let mut s = STATED_LATE.lock().unwrap_or_else(|e| e.into_inner());
            HAS_STATED_LATE.store(false, std::sync::atomic::Ordering::Release);
            std::mem::take(&mut *s)
        };
        for resource in stated {
            crate::resource::host_copy_stated(resource as This);
        }
    }
    if fast && !HAS_MADE_LATE.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let made = {
        let mut m = MADE_LATE.lock().unwrap_or_else(|e| e.into_inner());
        HAS_MADE_LATE.store(false, std::sync::atomic::Ordering::Release);
        std::mem::take(&mut *m)
    };
    if made.is_empty() {
        return;
    }
    let gather = larp_tracy::zone!("descriptor: collect waiting views");
    let batches: Vec<(usize, Vec<u64>)> = if fast {
        let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        for resource in made {
            if let Some(handles) = waiting.remove(&resource) {
                out.push((resource, handles));
            }
        }
        if waiting.is_empty() {
            HAS_WAITING.store(false, std::sync::atomic::Ordering::Release);
        }
        out
    } else {
        let mut out = Vec::new();
        for resource in made {
            if let Some(handles) = WAITING.lock().unwrap_or_else(|e| e.into_inner()).remove(&resource) {
                out.push((resource, handles));
            }
        }
        out
    };
    drop(gather);
    let _zone = larp_tracy::zone!("descriptor: publish waiting views");
    for (resource, handles) in batches {
        for handle in handles {
            // Only if the slot still holds a view of that texture: the
            // title may have written it since (and a view of another
            // texture without a host copy must go on waiting).
            // (Looked up first: the handle is read only while its heap is
            // there.)
            let Some((heap, index)) = shader_slot(handle) else {
                continue;
            };
            let same = match view(handle) {
                Some(View::Shader(r, _) | View::Unordered(r, _, _)) => r == resource,
                _ => false,
            };
            if same && let Some(Some(host)) = heap.host.get() {
                host.mirror(index, handle, true);
            }
        }
    }
}

fn record(handle: u64, view: View) {
    if write_record(handle, view) {
        mirror(handle, host::By::Write);
    }
}

/// Writes `view`'s record at `handle` without making the host slot. False
/// for no slot.
fn write_record(handle: u64, view: View) -> bool {
    if handle == 0 {
        return false;
    }
    // A sampler's slot is 16 bytes; a view's 32, whose words past the
    // record carry nothing.
    let carried = (!matches!(view, View::Sampler(_) | View::ConsoleSampler(_))).then_some([0; 5]);
    let [i, generation] = words_for(view);
    write_words(handle, i, generation, carried);
    true
}

/// Writes the record words of view entry `i` of `generation` at `handle`
/// (not 0); in a view's slot (32 bytes) with the five words `carried`
/// after them ([`Record::carried`]).
fn write_words(handle: u64, i: u32, generation: u32, carried: Option<[u32; 5]>) {
    let _writing = writing(handle);
    match carried {
        Some([a, b, c, d, e]) => {
            // SAFETY: the handle is a view's descriptor slot, 32 bytes.
            unsafe { (handle as *mut [u32; 8]).write_unaligned([VIEW_TAG, i, generation, a, b, c, d, e]) };
        }
        // SAFETY: the handle is a descriptor slot, at least 16 bytes.
        None => unsafe { (handle as *mut [u32; 3]).write_unaligned([VIEW_TAG, i, generation]) },
    }
}

/// A slot's record is read by threads other than the one that writes it:
/// the title writes records on its threads (view creation, descriptor
/// copies) while recording threads make host slots from them at binds and
/// the submitting thread at its drain ([`read_record`]). A record is
/// several words, and a read that met a write half done would take the
/// index of one record with the generation of another: a lookup that
/// misses, or names another view.
///
/// So every write of a record the layer makes is counted in a stripe of
/// record addresses ([`writing`]): the low bits of the stripe's word count
/// the writes under way, the bits above ([`STRIPE_DONE`]) the writes done.
/// A reader reads the stripe's word, the record, and the word again, and
/// keeps what it read only if no write was under way and none finished
/// meanwhile; else it reads again. The reader pays two loads and takes no
/// lock; writers in a stripe count with no lock either, and the stripes
/// normally occupy one aligned line each. With lanes, eight independent
/// counters share each line, reducing false waits without growing the tables.
///
/// The title's own stores into records are not counted: the pool's push
/// of a freed slot (`crate::slotfree`) stores one word, the free list's
/// link, over the tag, and the transient tables' fill
/// (`descriptor_table_fill`) copies each record as one 32-byte store. A
/// reader reads a record's first 16 bytes, which hold the tag, index and
/// generation, as one aligned 16-byte load ([`read_words`]), which the
/// processors with AVX the title needs carry out whole; against those
/// stores it reads the record before or after, never a mix.
#[repr(align(16))]
struct Stripe {
    writes: std::sync::atomic::AtomicU64,
    waiting: std::sync::atomic::AtomicU32,
}

const STRIPES: usize = 64;
const DISTRIBUTED_STRIPES: usize = 4096;
const LANES: usize = 8;
#[repr(align(128))]
struct StripeLine([Stripe; LANES]);

impl StripeLine {
    const fn new() -> Self {
        Self([const {
            Stripe { writes: std::sync::atomic::AtomicU64::new(0), waiting: std::sync::atomic::AtomicU32::new(0) }
        }; LANES])
    }
}

static STRIPE: [StripeLine; STRIPES] = [const { StripeLine::new() }; STRIPES];
static DISTRIBUTED_STRIPE: [StripeLine; DISTRIBUTED_STRIPES] = [const { StripeLine::new() }; DISTRIBUTED_STRIPES];

#[inline]
fn distributed_stripe_index(handle: u64) -> usize {
    let slot = handle >> 5;
    ((slot ^ (slot >> 12) ^ (slot >> 24)) as usize) & (DISTRIBUTED_STRIPES - 1)
}

// Take high product bits so slot strides like 4097, which cancel in the
// XOR fold, no longer send independent streams to one generation counter.
// Adjacent 16-byte halves of a 32-byte record must use the same counter.
#[inline]
fn record_lane(handle: u64) -> usize {
    let bits = (DISTRIBUTED_STRIPES * LANES).ilog2();
    ((handle >> 5).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (64 - bits)) as usize
}

enum RecordMap {
    Original,
    Distributed,
    Lanes,
}

#[inline]
fn record_map() -> &'static RecordMap {
    static MAP: std::sync::OnceLock<RecordMap> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        if std::env::var_os("LARP_DESCRIPTOR_LANES").is_some_and(|v| v == "1") {
            RecordMap::Lanes
        } else if std::env::var_os("LARP_DESCRIPTOR_DISTRIBUTED_STRIPES").is_some_and(|v| v == "1") {
            RecordMap::Distributed
        } else {
            RecordMap::Original
        }
    })
}

fn record_wait_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("LARP_DESCRIPTOR_ADDRESS_WAIT")
            // The test reader pauses after its simulated sleep so tests
            // can interleave a writer. All live maps can wake on publish.
            .map_or(!cfg!(test), |v| v == "1")
    })
}
/// A stripe's word: the writes under way below this, the writes done in
/// units of it.
const STRIPE_DONE: u64 = 1 << 16;

/// The stripe of the record at `handle`: by its 32-byte slot.
#[inline]
fn stripe(handle: u64) -> &'static Stripe {
    match record_map() {
        RecordMap::Original => &STRIPE[(handle >> 5) as usize % STRIPES].0[0],
        RecordMap::Distributed => &DISTRIBUTED_STRIPE[distributed_stripe_index(handle)].0[0],
        RecordMap::Lanes => {
            let lane = record_lane(handle);
            &DISTRIBUTED_STRIPE[lane / LANES].0[lane % LANES]
        }
    }
}

/// A write of the record at a handle under way ([`writing`]).
pub(crate) struct Writing(&'static Stripe, u64);

impl Drop for Writing {
    fn drop(&mut self) {
        // The record's words are stored before the write counts done.
        use std::sync::atomic::Ordering::SeqCst;
        let before = self.0.writes.fetch_add(STRIPE_DONE - 1, SeqCst);
        // Wake after the last writer publishes. Readers announce their wait
        // before rechecking the word, so either they see this publish or we
        // see them. WaitOnAddress covers a publish just before parking.
        if before % STRIPE_DONE == 1 && self.0.waiting.load(SeqCst) != 0
            && let Some(&(_, wake)) = crate::fence::address_wait()
        {
            let zone = larp_tracy::zone!("descriptor record: wake readers");
            // SAFETY: this is a permanent stripe, at the same address readers wait on.
            unsafe { wake(std::ptr::from_ref(&self.0.writes).cast()) };
            zone.text(format_args!("slot={:#x} stripe={:p} published={:#x}", self.1, self.0, before.wrapping_add(STRIPE_DONE - 1)));
        }
    }
}

/// The layer is about to write the record at `handle` (its stores follow,
/// and end when the guard goes): readers of the stripe read again until it
/// is done ([`Stripe`]). Holds no lock; nothing is to be waited for while
/// a guard is held.
pub(crate) fn writing(handle: u64) -> Writing {
    use std::sync::atomic::{Ordering, fence};
    let stripe = stripe(handle);
    stripe.writes.fetch_add(1, Ordering::Relaxed);
    // The count is seen before any of the record's words.
    fence(Ordering::Release);
    Writing(stripe, handle)
}

/// Spin iterations in [`read_record`] before parking for up to 1 ms.
///
/// 32 spins (~1 µs) caused command-list recording threads to hit 1 ms sleeps
/// on ordinary, unpreempted writes to other slots in the same stripe, producing
/// periodic 50–100 ms frame-time spikes on Windows (first measured in #923).
/// 2048 spins (~tens of µs) lets normal writers finish without sleeping while
/// still backing off to 1 ms when a writer is genuinely preempted.
const READ_SPINS: u32 = 2048;

/// The first `N` words of the record at `handle` (3: tag, index,
/// generation; 8: a view's whole record), never parts of two writes
/// ([`Stripe`]).
pub(crate) fn read_record<const N: usize>(handle: u64) -> [u32; N] {
    #[cfg(test)]
    use read_tests::{read_words, sleep, spin_loop};
    #[cfg(not(test))]
    use std::{hint::spin_loop, thread::sleep};
    use std::sync::atomic::{Ordering, fence};
    let stripe = stripe(handle);
    let mut spins_left = READ_SPINS;
    #[cfg(feature = "diagnostics")]
    let mut again = false;
    loop {
        let before = stripe.writes.load(Ordering::Acquire);
        if before.is_multiple_of(STRIPE_DONE) {
            let words = read_words::<N>(handle);
            // The words are read before the stripe is read again.
            fence(Ordering::Acquire);
            if stripe.writes.load(Ordering::Relaxed) == before {
                #[cfg(feature = "diagnostics")]
                if again {
                    RECORDS[READS_RETRIED].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                return words;
            }
        }
        #[cfg(feature = "diagnostics")]
        {
            again = true;
        }
        // A preempted lower-priority writer needs a runnable CPU to finish.
        // Yielding only to other runnable peers can keep all cores busy.
        if spins_left > 0 {
            spins_left -= 1;
            spin_loop();
        } else {
            // A raced read on a previously idle stripe has nothing to
            // wait for. Likewise, never park on a superseded generation.
            spins_left = READ_SPINS;
            if before.is_multiple_of(STRIPE_DONE) || stripe.writes.load(Ordering::Acquire) != before {
                continue;
            }
            let zone = larp_tracy::zone!("descriptor record: contended backoff");
            let result = if record_wait_enabled() && let Some(&(wait, _)) = crate::fence::address_wait() {
                use std::sync::atomic::Ordering::SeqCst;
                stripe.waiting.fetch_add(1, SeqCst);
                let result = if stripe.writes.load(SeqCst) == before && before % STRIPE_DONE != 0 {
                    // SAFETY: both words are aligned and live throughout the wait.
                    // The timeout bounds a missed wake; the stripe is checked again.
                    unsafe { wait(std::ptr::from_ref(&stripe.writes).cast(), (&raw const before).cast(), size_of::<u64>(), 1) }
                } else {
                    -1 // Already changed.
                };
                stripe.waiting.fetch_sub(1, SeqCst);
                result
            } else {
                sleep(std::time::Duration::from_millis(1));
                -2 // Timed fallback.
            };
            if larp_tracy::ON {
                let after = stripe.writes.load(Ordering::Relaxed);
                zone.text(format_args!("slot={handle:#x} stripe={stripe:p} before={before:#x} after={after:#x} result={result}"));
            }
        }
    }
}

/// The first `N` words at `handle`: at a 16-byte boundary (a slot of the
/// title's heaps) by 16-byte loads, each one access.
fn read_words<const N: usize>(handle: u64) -> [u32; N] {
    #[cfg(target_arch = "x86_64")]
    if handle.is_multiple_of(16) {
        let mut words = [0; N];
        for (k, part) in words.chunks_mut(4).enumerate() {
            // SAFETY: inside the slot (16 bytes at least, 32 for a view's
            // whole record), aligned; volatile, so one load of the 16 bytes.
            let four: [u32; 4] = unsafe {
                std::mem::transmute(((handle + 16 * k as u64) as *const core::arch::x86_64::__m128i).read_volatile())
            };
            part.copy_from_slice(&four[..part.len()]);
        }
        return words;
    }
    // SAFETY: the handle is a descriptor slot the title passes back.
    unsafe { (handle as *const [u32; N]).read_unaligned() }
}

/// Diagnostics, per frame: record reads that read again for a write of the
/// layer's under way in their stripe ([`read_record`]); records of texture
/// events written ([`event_record`]), and of them those that waited for a
/// making of their slot; ends of a linger refused at the null because the
/// slot was held, shown or made again since (`host::HostHeap::unmake_shown`);
/// slots made again whatever their record ([`remake`]), and of them those
/// kept on what they showed (`host::HostHeap::remake`).
#[cfg(feature = "diagnostics")]
pub(crate) static RECORDS: [std::sync::atomic::AtomicU64; 6] = [const { std::sync::atomic::AtomicU64::new(0) }; 6];
#[cfg(feature = "diagnostics")]
pub(crate) const READS_RETRIED: usize = 0;
#[cfg(feature = "diagnostics")]
pub(crate) const EVENT_WRITES: usize = 1;
#[cfg(feature = "diagnostics")]
pub(crate) const EVENT_WRITES_WAITED: usize = 2;
#[cfg(feature = "diagnostics")]
pub(crate) const LINGER_REFUSED: usize = 3;
#[cfg(feature = "diagnostics")]
pub(crate) const REMADE: usize = 4;
#[cfg(feature = "diagnostics")]
pub(crate) const REMADE_KEPT: usize = 5;

/// The report's line of [`RECORDS`] (diagnostics builds).
#[cfg(feature = "diagnostics")]
pub(crate) fn records_line(frames: f64) {
    let [retried, events, waited, refused, remade, kept] =
        RECORDS.each_ref().map(|c| c.swap(0, std::sync::atomic::Ordering::Relaxed) as f64 / frames);
    tracing::debug!(
        "  view records per frame: {retried:.2} reads read again for a write under way; {events:.1} written by \
         texture events, {waited:.2} of them after a making of their slot; {refused:.2} ends of a linger refused at \
         the null (the slot held, shown or made again since); {remade:.1} slots made again whatever their record, \
         {kept:.2} of them kept on what they showed"
    );
}

/// Table entries whose view a release ended ([`forget`]): the last
/// [`ENDED_LOG`] of them as (count after it, entry), and in [`ENDED_COUNT`]
/// how many there were. For what keeps, from one frame to the next, what a
/// slot's view reads without a draw naming the slot (`crate::draw`'s pass
/// over the buffer views shaders pick by index): it hears of a release
/// here. A table's entry hears of it at once (`stage::forgot`).
static ENDED: std::sync::Mutex<std::collections::VecDeque<(u64, u32)>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
static ENDED_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Entries [`ENDED`] keeps: after more releases than this between two asks,
/// the asker is told that it does not have them all.
const ENDED_LOG: usize = 1 << 18;

/// How many table entries releases have ended so far. A record read after
/// this count names a view a later release ends only with a later count.
pub(crate) fn ended_count() -> u64 {
    ENDED_COUNT.load(std::sync::atomic::Ordering::SeqCst)
}

/// The table entries whose views releases ended with counts in
/// `(after, upto]`; `None` if the log no longer has them all.
#[cfg(feature = "diagnostics")]
pub(crate) fn ended_in(after: u64, upto: u64) -> Option<Vec<u32>> {
    let mut ended = Vec::new();
    ended_into(after, upto, &mut ended).then_some(ended)
}

/// Fills reusable scratch with the same log interval.
pub(crate) fn ended_into(after: u64, upto: u64, out: &mut Vec<u32>) -> bool {
    out.clear();
    if upto <= after {
        return true;
    }
    let log = ENDED.lock().unwrap_or_else(|e| e.into_inner());
    if log.front().is_none_or(|e| e.0 > after + 1) {
        return false;
    }
    out.extend(log.iter().rev().skip_while(|e| e.0 > upto).take_while(|e| e.0 > after).map(|e| e.1));
    true
}

/// The table entry the record at `handle` names, if it names one: a view of
/// a resource object, which that resource's release ends ([`forget`]). A
/// view its record holds whole is of no resource object.
pub(crate) fn entry_at(handle: u64) -> Option<u32> {
    if handle == 0 {
        return None;
    }
    let [tag, i, generation] = read_record::<3>(handle);
    (tag == VIEW_TAG && generation >> KIND_SHIFT == 0).then_some(i)
}

/// The resource table entry of a validated mirror record.
pub(crate) fn entry_for_key(key: u64) -> Option<u32> {
    (key >> (32 + KIND_SHIFT) == 0).then_some(key as u32)
}

/// The title released `resource`: the views naming it go stale.
pub(crate) fn forget(resource: usize) {
    if !desc_texture_made_fast_opt_enabled() || HAS_WAITING.load(std::sync::atomic::Ordering::Acquire) {
        let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
        waiting.remove(&resource);
        if waiting.is_empty() {
            HAS_WAITING.store(false, std::sync::atomic::Ordering::Release);
        }
    }
    let mut views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(entries) = views.by_resource.remove(&resource) else {
        return;
    };
    if core_desc_low01_opt() {
        let mut forgotten = std::mem::take(&mut views.forgotten_scratch);
        forgotten.clear();
        for i in entries {
            let (view, generation) = views.list[i as usize].clone();
            // Entries freed through a view's other resource may hold another
            // view by now.
            if views.index.get(&view) != Some(&i) || !view.resources().contains(&resource) {
                continue;
            }
            views.index.remove(&view);
            // (Below the bits that say a record is no table entry.)
            let new_gen = ((generation + 1) & GENERATIONS).max(1);
            views.list[i as usize].1 = new_gen;
            view_slot_invalidate(i, new_gen);
            // The view's other resource (a counter) keeps a stale entry, which
            // `forget` of that resource skips.
            views.free.push(i);
            forgotten.push((i, generation));
        }
        if !forgotten.is_empty() {
            // Under the views' lock, after the generation is changed: a record read
            // after a count names no view this release ended at or before it.
            let mut ended = ENDED.lock().unwrap_or_else(|e| e.into_inner());
            for &(i, _) in &forgotten {
                if ended.len() == ENDED_LOG {
                    ended.pop_front();
                }
                // (The count is given under the log's lock: the log's are in order.)
                ended.push_back((ENDED_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1, i));
            }
            drop(ended);
            // Under `VIEWS` lock (without holding `ENDED` lock): a staged view made
            // of the entry after this asks for its generation and finds the new one.
            for &(i, generation) in &forgotten {
                stage::forgot(i, generation);
            }
        }
        forgotten.clear();
        if forgotten.capacity() > 1024 {
            forgotten.shrink_to(1024);
        }
        views.forgotten_scratch = forgotten;
    } else {
        // Under the views' lock, after the generation is changed: a record read
        // after a count names no view this release ended at or before it.
        let mut ended = ENDED.lock().unwrap_or_else(|e| e.into_inner());
        for i in entries {
            let (view, generation) = views.list[i as usize].clone();
            // Entries freed through a view's other resource may hold another
            // view by now.
            if views.index.get(&view) != Some(&i) || !view.resources().contains(&resource) {
                continue;
            }
            views.index.remove(&view);
            // (Below the bits that say a record is no table entry.)
            let new_gen = ((generation + 1) & GENERATIONS).max(1);
            views.list[i as usize].1 = new_gen;
            view_slot_invalidate(i, new_gen);
            // The view's other resource (a counter) keeps a stale entry, which
            // `forget` of that resource skips.
            views.free.push(i);
            if ended.len() == ENDED_LOG {
                ended.pop_front();
            }
            // (The count is given under the log's lock: the log's are in order.)
            ended.push_back((ENDED_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1, i));
            // Under the lock: a staged view made of the entry after this asks
            // for its generation and finds the new one.
            stage::forgot(i, generation);
        }
    }
}

/// The view the record words `i` and `generation` name: the one they hold
/// whole, or the view of entry `i` if `generation` is still its own.
fn view_at(i: u32, generation: u32) -> Option<View> {
    match generation >> KIND_SHIFT {
        0 => {
            if core_desc_low01_opt() && (i as usize) < VIEW_MAX_PAGES * VIEW_PAGE {
                return view_slot_read(i, generation);
            }
            let views = VIEWS.lock().unwrap_or_else(|e| e.into_inner());
            let (view, current) = views.list.get(i as usize)?;
            (*current == generation).then(|| view.clone())
        }
        CONSTANT => Some(constant_of(i, generation)),
        PLACED | MIP => placed_of(i, generation),
        _ => None,
    }
}

/// Diagnostics: what the record at a handle names ([`named`]).
#[cfg(feature = "diagnostics")]
pub(crate) enum Named {
    /// The handle is no slot of a shader-visible view heap.
    Outside,
    /// No record of ours: the record's first word (0 from the title's free
    /// of the slot until its pool has it back, `crate::slotfree`).
    None(u32),
    /// A record of a view that has ended (its resource was released).
    Ended,
    View(View),
}

/// Diagnostics: what the record at `handle` names, for a reader of slot
/// numbers the title wrote into data (`crate::tableslots`).
#[cfg(feature = "diagnostics")]
pub(crate) fn named(handle: u64) -> Named {
    if !shader_slot(handle).is_some_and(|(heap, _)| !heap.samplers()) {
        return Named::Outside;
    }
    let [tag, i, generation] = read_record::<3>(handle);
    if tag != VIEW_TAG {
        return Named::None(tag);
    }
    view_at(i, generation).map_or(Named::Ended, Named::View)
}

/// The view recorded at `handle`, if one is (and its resource is alive).
pub(crate) fn view(handle: u64) -> Option<View> {
    if handle == 0 {
        return None;
    }
    let [tag, i, generation] = read_record::<3>(handle);
    if tag != VIEW_TAG {
        return None;
    }
    view_at(i, generation)
}

/// A best-effort snapshot for speculative work that can skip a busy slot.
pub(crate) fn view_if_uncontended(handle: u64) -> Option<View> {
    use std::sync::atomic::{Ordering, fence};
    let stripe = stripe(handle);
    let before = stripe.writes.load(Ordering::Acquire);
    if !before.is_multiple_of(STRIPE_DONE) {
        return None;
    }
    let [tag, index, generation] = read_words::<3>(handle);
    fence(Ordering::Acquire);
    if tag != VIEW_TAG || stripe.writes.load(Ordering::Relaxed) != before {
        return None;
    }
    view_at(index, generation)
}

/// The address in the record words `i` and `generation`, if they name a
/// view of placed memory whole ([`placed_words`]).
pub(crate) fn placed_address(i: u32, generation: u32) -> Option<u64> {
    (generation >> KIND_SHIFT == PLACED).then(|| payload(i, generation) & ((1 << PLACED_ADDRESS_BITS) - 1))
}

/// A view's record as [`write_words`] wrote it into its 32-byte slot: the
/// words `i` and `generation`, and the five after them. Those carry the
/// staging slot of the host view of a view of per-frame memory, made when
/// the title made the view, or the address and length of the bytes of the
/// fed heap such a view reads (no host view made), or the entry of a shader
/// view of a placed texture or a mip handle (`stage::carry`), for a bind to
/// name without a lookup; zero for any other view. The title's table fill copies a slot's
/// 32 bytes whole (`descriptor_table_fill`) and its device calls copy slots
/// whole ([`copy_simple`]); bytes 12 to 32 are the layer's alone.
#[derive(Clone, Copy)]
pub(crate) struct Record {
    pub(crate) i: u32,
    pub(crate) generation: u32,
    pub(crate) carried: [u32; 5],
}

/// The record at `handle` (a slot of a view heap), if it names a view that
/// is no constant buffer view (those name host memory of the draw's own):
/// what a staged view is found by (`stage`).
pub(crate) fn staged_record(handle: u64) -> Option<Record> {
    // (The handle is a view's descriptor slot the title passes back, 32
    // bytes.)
    let [tag, i, generation, a, b, c, d, e] = read_record::<8>(handle);
    (tag == VIEW_TAG && generation >> KIND_SHIFT != CONSTANT).then_some(Record { i, generation, carried: [a, b, c, d, e] })
}

/// Reads the 32-byte descriptor slot at `handle` once and returns both the
/// parsed [`Record`] (if non-CBV) and the raw `[u64; 4]` words for tablefill
/// hashing / carry comparison.
#[inline]
/// Reads the raw 32-byte descriptor slot at `handle` without decoding [`Record`].
pub(crate) fn read_raw_slot(handle: u64) -> [u64; 4] {
    // SAFETY: 32-byte descriptor slot in the title's view heap.
    unsafe { (handle as *const [u64; 4]).read_unaligned() }
}

/// Decodes the view of a descriptor already read from an immutable transient table.
pub(crate) fn view_from_raw(raw: [u64; 4]) -> Option<View> {
    let [head, tail, ..] = raw;
    (head as u32 == VIEW_TAG).then(|| view_at((head >> 32) as u32, tail as u32)).flatten()
}

/// The range of a directly encoded constant view, from an immutable table.
#[inline]
pub(crate) fn constant_from_raw(raw: &[u64; 4]) -> Option<(u64, u32)> {
    let generation = raw[1] as u32;
    (raw[0] as u32 == VIEW_TAG && generation >> KIND_SHIFT == CONSTANT)
        .then(|| constant_range((raw[0] >> 32) as u32, generation))
}

/// Decodes a [`Record`] from raw 32-byte slot words read by [`read_raw_slot`].
#[inline]
pub(crate) fn record_from_raw(raw: [u64; 4]) -> Option<Record> {
    let w0 = raw[0];
    let tag = w0 as u32;
    let i = (w0 >> 32) as u32;
    let w1 = raw[1];
    let generation = w1 as u32;
    (tag == VIEW_TAG && generation >> KIND_SHIFT != CONSTANT).then_some(Record {
        i,
        generation,
        carried: [
            (w1 >> 32) as u32,
            raw[2] as u32,
            (raw[2] >> 32) as u32,
            raw[3] as u32,
            (raw[3] >> 32) as u32,
        ],
    })
}


/// A description of `N` words, if the title passes one.
fn words<const N: usize>(desc: *const [u32; N]) -> Option<[u32; N]> {
    // SAFETY: the title passes a description or null.
    (!desc.is_null()).then(|| unsafe { desc.read_unaligned() })
}

/// Device method.
pub(crate) extern "system" fn create_cbv(_: This, desc: *const [u32; 4], handle: u64) {
    let _zone = larp_tracy::zone_fine!("views: the title creates a view");
    if let Some([lo, hi, size, _]) = words(desc) {
        let address = u64::from(lo) | u64::from(hi) << 32;
        record(handle, View::Constant(address, size));
    }
}

/// Device method.
pub(crate) extern "system" fn create_srv(
    _: This,
    resource: This,
    desc: *const [u32; 10],
    handle: u64,
) {
    let _zone = larp_tracy::zone_fine!("views: the title creates a view");
    record(handle, View::Shader(resource as usize, words(desc)));
}

/// Device method.
pub(crate) extern "system" fn create_uav(
    _: This,
    resource: This,
    counter: This,
    desc: *const [u32; 10],
    handle: u64,
) {
    let _zone = larp_tracy::zone_fine!("views: the title creates a view");
    let view = View::Unordered(resource as usize, counter as usize, words(desc));
    record(handle, view);
}

/// Device methods 0x230 and 0x238: shader resource and unordered access
/// views of memory the title placed itself, `(resource desc, view desc,
/// handle)`.
pub(crate) extern "system" fn create_placed_srv(
    _: This,
    resource: *const [u32; 14],
    desc: *const [u32; 16],
    handle: u64,
) {
    let _zone = larp_tracy::zone_fine!("views: the title creates a view");
    if let (Some(mut resource), Some(mut desc)) = (words(resource), words(desc)) {
        if crate::tablefill::etw_desc_opt_enabled() {
            resource[1] = 0;
            resource[13] = 0;
            normalize_placed_desc_in_place(false, &mut desc);
        } else {
            resource = crate::resource::placed_desc_key(&resource);
            desc = normalize_placed_desc(false, &desc);
        }
        // A mip handle where the address was: the view of the handle's
        // texture (`crate::mips`; the title's view writers call it directly).
        if crate::mips::is_handle(u64::from(desc[10]) | u64::from(desc[11]) << 32) {
            crate::mips::view_of(&resource, &desc, handle, true);
            return;
        }
        let view = View::Placed(false, resource, desc);
        // A texture of `crate::texevents`: its levels go up now, and the
        // slot is made after their copy, at the next submission.
        if crate::texevents::takes(&view) {
            crate::texevents::placed(&view);
            if handle != 0 {
                event_record(handle, view);
            }
            return;
        }
        crate::texevents::left(&view);
        placed_record(handle, view);
    }
}

/// The record of `view`, a view of a mip handle (`crate::mips`), written at
/// the title slot `handle`, as a texture event's ([`event_record`]).
pub(crate) fn write_mip_view(handle: u64, view: View) {
    let _mip_time = larp_tracy::mip_timing().then(|| larp_tracy::zone!("phase 64: write mip view"));
    event_record(handle, view);
}

/// The record of a texture event's `view` (a placed texture of
/// `crate::texevents`, [`create_placed_srv`], or a view of a mip handle,
/// [`write_mip_view`]) written at the title slot `handle`, its slot made at
/// the next drain after the texture's copies.
///
/// The record is the slot's own (`crate::texevents::slot_writing`): a
/// making judges a record of the registry by whether it is the slot's own
/// or copied into it (`crate::texevents::hold`), and so the record it reads
/// and the slot's own record it compares with must be of one time. Every
/// making holds its host heap's lock over the slot's records
/// (`host::HostHeap::mirror_by`) from its read of the record to the end of
/// its judgement; the record and its note as the slot's own are written
/// under that lock ([`apart_from_makings`]), so a making reads both before
/// the write or both after it.
fn event_record(handle: u64, view: View) {
    let ([i, generation], carried) = if desc_placed_fast_opt_enabled() {
        let [i, generation] = words_for_ref::<false>(&view);
        let carried = stage::carry(&view, i, generation);
        ([i, generation], carried)
    } else {
        let host = view.clone();
        let [i, generation] = words_for(view);
        let carried = stage::carry(&host, i, generation);
        ([i, generation], carried)
    };
    #[cfg(feature = "diagnostics")]
    RECORDS[EVENT_WRITES].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    apart_from_makings(handle, || {
        crate::texevents::slot_writing(handle, u64::from(generation) << 32 | u64::from(i));
        write_words(handle, i, generation, Some(carried));
    });
    crate::texevents::slot_written(handle);
    host::prepared::offer(i, generation);
}

/// Runs `f`, a write at `handle`, while no making of the slot's host slot
/// runs: under its host heap's lock over the slots' records
/// (`host::HostHeap::apart`), or, before the host heap is made, under the
/// lock its making replays the slots written by then under ([`Heap::host`]).
/// `f` may take the texture registry's lock (after those, as every making
/// does) and no lock of this module's.
fn apart_from_makings<R>(handle: u64, f: impl FnOnce() -> R) -> R {
    let Some((heap, index)) = shader_slot(handle) else {
        return f();
    };
    if let Some(host) = heap.host.get() {
        return match host {
            Some(host) => host.apart(index, f),
            None => f(),
        };
    }
    let pending = heap.pending.lock().unwrap_or_else(|e| e.into_inner());
    match heap.host.get() {
        Some(Some(host)) => {
            drop(pending);
            host.apart(index, f)
        }
        _ => f(),
    }
}

pub(crate) extern "system" fn create_placed_uav(
    _: This,
    resource: *const [u32; 14],
    desc: *const [u32; 16],
    handle: u64,
) {
    let _zone = larp_tracy::zone_fine!("views: the title creates a view");
    if let (Some(mut resource), Some(mut desc)) = (words(resource), words(desc)) {
        if crate::tablefill::etw_desc_opt_enabled() {
            resource[1] = 0;
            resource[13] = 0;
            normalize_placed_desc_in_place(true, &mut desc);
        } else {
            resource = crate::resource::placed_desc_key(&resource);
            desc = normalize_placed_desc(true, &desc);
        }
        placed_record(handle, View::Placed(true, resource, desc));
    }
}

/// [`record`] of a view of placed memory: a view of per-frame memory has
/// its host view made now, by the calling thread, and its record carries
/// the slot, or it reads bytes of the fed heap and its record carries their
/// place ([`Record::carried`], `stage::carry`).
fn placed_record(handle: u64, view: View) {
    if handle == 0 {
        return;
    }
    if desc_placed_fast_opt_enabled() {
        let [i, generation] = words_for_ref::<true>(&view);
        let carried = stage::carry(&view, i, generation);
        write_words(handle, i, generation, Some(carried));
        if let Some((heap, index)) = shader_slot(handle) {
            if let Some(host) = heap.host.get() {
                if let Some(host) = host {
                    host.remake(index, handle, host::By::Write);
                }
                return;
            }
            mirror_heap(heap, index, handle, host::By::Write);
        }
        return;
    }
    let host = view.clone();
    let [i, generation] = words_for(view);
    let carried = stage::carry(&host, i, generation);
    write_words(handle, i, generation, Some(carried));
    // With the padding normalized ([`normalize_placed_desc`]) a view of a
    // texture placed where one of the same shape was gets the record that
    // view had, so the slot would be taken for unchanged and keep the old
    // texture's copy, which the old texture's release then makes null (black
    // squares until something makes the slot again, seen at load-in). The
    // title's create always makes the slot, as every create did when the
    // padding made each record new.
    if let Some((heap, index)) = shader_slot(handle)
        && let Some(Some(host)) = heap.host.get()
    {
        host.remake(index, handle, host::By::Write);
        return;
    }
    mirror(handle, host::By::Write);
}

/// Device method.
pub(crate) extern "system" fn create_sampler(_: This, desc: *const [u32; 13], handle: u64) {
    if let Some(desc) = words(desc) {
        record(handle, View::Sampler(desc));
    }
}

/// Device method 0x1e8.
pub(crate) extern "system" fn create_sampler_x(_: This, desc: *const [u32; 27], handle: u64) {
    if let Some(desc) = words(desc) {
        record(handle, View::ConsoleSampler(desc));
    }
}

/// Device method: `count` descriptors of `kind` from `src` to `dst`.
pub(crate) extern "system" fn copy_simple(_: This, count: u32, dst: u64, src: u64, kind: u32) {
    let _zone = larp_tracy::zone_fine!("views: the title copies views");
    let step = u64::from(increment(kind).unwrap_or(0));
    let len = u64::from(count) * step;
    if dst != 0 && src != 0 {
        if core_desc_low01_opt() && !matches!(kind, VIEWS_KIND | SAMPLERS) {
            // RTV/DSV slots are never read via `read_record`/`STRIPE` and are never
            // registered in `SHADER_HEAPS`; a single memmove avoids 2*count atomic RMWs.
            // SAFETY: both ranges are descriptor slots the title owns.
            unsafe { std::ptr::copy(src as *const u8, dst as *mut u8, len as usize) };
            return;
        }
        // Slot by slot, each write counted in its stripe ([`writing`]); from
        // the last slot back where the destination overlaps the source past
        // its start, as a copy of the whole range would.
        let back = dst > src && dst < src + len;
        for k in 0..u64::from(count) {
            let at = (if back { u64::from(count) - 1 - k } else { k }) * step;
            let _writing = writing(dst + at);
            // SAFETY: both ranges are descriptor slots the title owns.
            unsafe { std::ptr::copy((src + at) as *const u8, (dst + at) as *mut u8, step as usize) };
        }
        // Resolve the destination heap once for the whole contiguous copy instead
        // of repeating `shader_slot` per descriptor.
        if let Some((heap, base)) = shader_slot(dst) {
            let same_heap = dst.saturating_add(len) <= heap.end();
            if same_heap && let Some(host) = heap.host.get() {
                if let Some(host) = host {
                    for i in 0..count {
                        host.mirror_by(base + i, dst + u64::from(i) * step, host::By::Write);
                    }
                }
            } else {
                for i in 0..u64::from(count) {
                    mirror(dst + i * step, host::By::Write);
                }
            }
        } else {
            for i in 0..u64::from(count) {
                mirror(dst + i * step, host::By::Write);
            }
        }
        // The only writes into the title's persistent tables.
        if kind == VIEWS_KIND {
            crate::tablefill::written(dst, len);
        }
    }
}

/// Device method: ranges of descriptors (start and count each) gathered
/// from the sources and scattered to the destinations, in order.
#[allow(clippy::too_many_arguments)] // the method's own arguments
pub(crate) extern "system" fn copy(
    _: This,
    dst_ranges: u32,
    dst_starts: *const u64,
    dst_sizes: *const u32,
    src_ranges: u32,
    src_starts: *const u64,
    src_sizes: *const u32,
    kind: u32,
) {
    let _zone = larp_tracy::zone_fine!("views: the title copies views");
    let Some(step) = increment(kind) else {
        return;
    };
    // Each range as (start, count); a null size array means one descriptor
    // per range.
    let ranges = |n: u32, starts: *const u64, sizes: *const u32| -> Vec<(u64, u32)> {
        (0..n as usize)
            .map(|i| {
                // SAFETY: the title passes `n` starts and sizes (or null sizes).
                unsafe {
                    (
                        *starts.add(i),
                        if sizes.is_null() { 1 } else { *sizes.add(i) },
                    )
                }
            })
            .collect()
    };
    if dst_starts.is_null() || src_starts.is_null() {
        return;
    }
    let src = ranges(src_ranges, src_starts, src_sizes);
    let mut dst = ranges(dst_ranges, dst_starts, dst_sizes).into_iter();
    let (mut to, mut room) = dst.next().unwrap_or((0, 0));
    for (mut from, mut left) in src {
        while left > 0 {
            while room == 0 {
                let Some(next) = dst.next() else { return };
                (to, room) = next;
            }
            let n = left.min(room);
            copy_simple(std::ptr::null(), n, to, from, kind);
            let bytes = u64::from(n) * u64::from(step);
            (to, from, room, left) = (to + bytes, from + bytes, room - n, left - n);
        }
    }
}

/// The view recorded at `handle`, if one is.
pub(crate) fn rtv_record(handle: u64) -> Option<RtvRecord> {
    tagged_record(handle, RTV_TAG)
}

/// The depth view recorded at `handle`, if one is.
pub(crate) fn dsv_record(handle: u64) -> Option<RtvRecord> {
    tagged_record(handle, DSV_TAG)
}

fn tagged_record(handle: u64, tag: u32) -> Option<RtvRecord> {
    if handle == 0 {
        return None;
    }
    // SAFETY: the handle is a descriptor slot the title passes back.
    let record = unsafe { (handle as *const RtvRecord).read_unaligned() };
    (record.tag == tag).then_some(record)
}

/// Device method.
pub(crate) extern "system" fn create_heap(
    _: This,
    desc_ptr: *const HeapDesc,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    // SAFETY: the title passes a description (null is tolerated).
    let Some(&desc) = (unsafe { desc_ptr.as_ref() }) else {
        return E_INVALIDARG;
    };
    let Some(size) = increment(desc.kind).map(|i| u64::from(i) * u64::from(desc.count.max(1)))
    else {
        return E_INVALIDARG;
    };
    // SAFETY: read only as a hint: a title that passes the plain
    // description has its own stack or data after it.
    let placement = unsafe { desc_ptr.add(1).cast::<Placement>().read_unaligned() };
    // shortcut: a placement is recognised by its size matching the count,
    // since the plain and extended descriptions share the slot and the
    // interface version; find the flag that tells them apart if a title
    // trips over this.
    let placed = placement.address != 0 && placement.size == size;
    tracing::debug!(?desc, placed, "descriptor heap: created");
    let (start, memory) = if placed {
        (placement.address, None)
    } else {
        match Memory::zeroed(size, 64) {
            Ok(memory) => (memory.address(), Some(memory)),
            Err(hr) => return hr,
        }
    };
    let visible = desc.flags & SHADER_VISIBLE != 0 && matches!(desc.kind, VIEWS_KIND | SAMPLERS);
    let heap = Box::new(Heap {
        object: Object::new(&FUNCTIONS),
        desc,
        start,
        memory,
        host: std::sync::OnceLock::new(),
        pending: Default::default(),
    });
    if visible {
        let at = std::ptr::from_ref::<Heap>(&heap) as usize;
        shader_heaps_change(|heaps| heaps.push((start, start + size, at)));
    }
    object::hand_out(DESCRIPTOR_HEAP, heap, iid, &HEAP_IIDS, out)
}

extern "system" fn query(this: This, iid: *const Iid, out: *mut This) -> HRESULT {
    let found = object::is(iid, &HEAP_IIDS).then_some(this);
    object::answer(DESCRIPTOR_HEAP, iid, found, out)
}
extern "system" fn release(this: This) -> u32 {
    object::release_boxed::<Heap>(this)
}
extern "system" fn desc(this: This, out: *mut HeapDesc) {
    if !out.is_null() {
        // SAFETY: checked non-null; the title passes room for a description.
        unsafe { out.write(heap(this).desc) };
    }
}
/// The same address for the CPU and the GPU start.
extern "system" fn start(this: This) -> u64 {
    heap(this).start
}

/// IUnknown 3, object 4, device child 1, heap 3.
static FUNCTIONS: Table<24> = {
    let mut f = object::d3d12_object(object::missing_table::<DESCRIPTOR_HEAP, 24>());
    f[0] = query as *const ();
    f[2] = release as *const ();
    f[7] = object::parent_device as *const (); // 0x38
    f[8] = desc as *const (); // 0x40
    f[9] = start as *const (); // 0x48 CPU
    f[10] = start as *const (); // 0x50 GPU
    Table(f)
};

#[cfg(test)]
mod tests {
    use super::*;
    use super::{normalize_placed_desc, shape_of};

    #[test]
    fn normalize_placed_desc_preserves_tex1d_array_srv_min_lod_clamp() {
        let mut a = [0xDEAD_BEEF; 16];
        a[0] = 28; // DXGI_FORMAT_R8G8B8A8_UNORM
        a[1] = 3; // D3D12_SRV_DIMENSION_TEXTURE1DARRAY
        a[2] = 0x1688; // Shader4ComponentMapping
        a[3] = 0xCAFE_BABE; // alignment padding (must be zeroed)
        a[4] = 0; // MostDetailedMip
        a[5] = 4; // MipLevels
        a[6] = 1; // FirstArraySlice
        a[7] = 2; // ArraySize
        a[8] = 2.0f32.to_bits(); // ResourceMinLODClamp (must survive)
        a[9] = 0xBAAD_F00D; // union tail padding (must be zeroed)
        a[10] = 0x1111_2222; // placed address lo
        a[11] = 0x0000_0001; // placed address hi
        // a[12..16] stay 0xDEAD_BEEF (console trailing fields, must be zeroed)

        let norm_a = normalize_placed_desc(false, &a);
        assert_eq!(norm_a[3], 0, "SRV alignment padding word 3 must be zeroed");
        assert_eq!(
            norm_a[8],
            2.0f32.to_bits(),
            "Texture1DArray SRV ResourceMinLODClamp (word 8) must be preserved"
        );
        assert_eq!(norm_a[9], 0, "SRV union tail word 9 must be zeroed");
        assert_eq!(norm_a[10], a[10]);
        assert_eq!(norm_a[11], a[11]);
        assert_eq!(&norm_a[12..], &[0, 0, 0, 0], "console trailing words 12..16 must be zeroed");

        let mut b = a;
        b[8] = 3.0f32.to_bits();
        let resource = [0u32; 14];
        assert_ne!(
            shape_of(false, &resource, &a).0,
            shape_of(false, &resource, &b).0,
            "Texture1DArray SRVs with different ResourceMinLODClamp must produce distinct Shape keys"
        );

        let mut a_dirty = a;
        a_dirty[3] = 0x1234_5678;
        a_dirty[9] = 0x8765_4321;
        a_dirty[12] = 0xAAAA_BBBB;
        assert_eq!(
            shape_of(false, &resource, &a).0,
            shape_of(false, &resource, &a_dirty).0,
            "identical Texture1DArray SRVs with different padding/tail garbage must produce the same Shape key"
        );

        // UAV Texture1DArray uses 5 words (0..5); words 5..10 remain zeroed.
        let mut uav = [0xDEAD_BEEF; 16];
        uav[0] = 28;
        uav[1] = 3; // D3D12_UAV_DIMENSION_TEXTURE1DARRAY
        uav[2] = 0; // MipSlice
        uav[3] = 1; // FirstArraySlice
        uav[4] = 2; // ArraySize
        uav[10] = 0x3333_4444;
        uav[11] = 0x0000_0002;
        let norm_uav = normalize_placed_desc(true, &uav);
        assert_eq!(&norm_uav[..5], &uav[..5]);
        assert_eq!(&norm_uav[5..10], &[0; 5]);
        assert_eq!(norm_uav[10], uav[10]);
        assert_eq!(norm_uav[11], uav[11]);
        assert_eq!(&norm_uav[12..], &[0; 4]);
    }

    #[test]
    fn core_desc_low01_opt_toggle_parsing() {
        assert!(parse_core_desc_low01_opt(None));
        assert!(parse_core_desc_low01_opt(Some("1")));
        assert!(parse_core_desc_low01_opt(Some("true")));
        assert!(parse_core_desc_low01_opt(Some("ON")));
        assert!(parse_core_desc_low01_opt(Some("")));
        assert!(!parse_core_desc_low01_opt(Some("0")));
        assert!(!parse_core_desc_low01_opt(Some("false")));
        assert!(!parse_core_desc_low01_opt(Some("OFF")));
        assert!(!parse_core_desc_low01_opt(Some("  No ")));
    }

    #[test]
    fn view_slot_round_trips_all_variants_and_invalidation() {
        let desc10 = [1u32, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        let samp13 = std::array::from_fn(|k| 0x100 + k as u32);
        let csamp27 = std::array::from_fn(|k| 0x200 + k as u32);
        let res14 = std::array::from_fn(|k| 0x300 + k as u32);
        let desc16 = std::array::from_fn(|k| 0x400 + k as u32);
        let cases = [
            View::Constant(0x0000_1234_5678_9abc, 4096),
            View::Shader(0x1122_3344, None),
            View::Shader(0x5566_7788, Some(desc10)),
            View::Unordered(0x1010_2020, 0x3030_4040, None),
            View::Unordered(0x1010_2021, 0x3030_4041, Some(desc10)),
            View::Sampler(samp13),
            View::ConsoleSampler(csamp27),
            View::Placed(false, res14, desc16),
            View::Placed(true, res14, desc16),
        ];
        let slot = ViewSlot::new();
        assert_eq!(slot.read(1), None);
        for (idx, view) in cases.iter().enumerate() {
            let generation = (idx as u32) + 1;
            slot.write(generation, view);
            assert_eq!(slot.read(generation).as_ref(), Some(view));
            assert_eq!(slot.read(generation + 1), None);
            slot.invalidate(generation + 1);
            assert_eq!(slot.read(generation), None);
            assert_eq!(slot.read(generation + 1), None);
        }
    }

    #[test]
    fn view_at_lockfree_and_forget_lifecycle() {
        let res = 0x7fff_0001_0000usize;
        let desc10 = [42u32, 4, 0, 1, 2, 3, 4, 5, 6, 7];
        let srv = View::Shader(res, Some(desc10));
        let sampler = View::Sampler(std::array::from_fn(|k| 0x7000 + k as u32));

        let [srv_i, srv_gen] = words_for(srv.clone());
        assert_eq!(srv_gen >> KIND_SHIFT, 0);
        // Deduplication hit returns the exact same entry and generation.
        assert_eq!(words_for(srv.clone()), [srv_i, srv_gen]);
        assert_eq!(view_slot_read(srv_i, srv_gen), Some(srv.clone()));
        assert_eq!(view_at(srv_i, srv_gen), Some(srv.clone()));

        let [samp_i, samp_gen] = words_for(sampler.clone());
        assert_eq!(view_slot_read(samp_i, samp_gen), Some(sampler.clone()));
        assert_eq!(view_at(samp_i, samp_gen), Some(sampler.clone()));

        forget(res);
        assert_eq!(view_slot_read(srv_i, srv_gen), None);
        assert_eq!(view_at(srv_i, srv_gen), None);
        // Unrelated sampler stays valid.
        assert_eq!(view_at(samp_i, samp_gen), Some(sampler));
    }

    #[test]
    fn view_slot_concurrent_readers_and_writer() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let slot = Arc::new(ViewSlot::new());
        let done = Arc::new(AtomicBool::new(false));
        let v_a = View::Shader(0xaaaa_1111, Some([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]));
        let v_b = View::ConsoleSampler(std::array::from_fn(|k| 0x9000 + k as u32));

        let mut readers = Vec::new();
        for _ in 0..4 {
            let s = Arc::clone(&slot);
            let d = Arc::clone(&done);
            let a = v_a.clone();
            let b = v_b.clone();
            readers.push(std::thread::spawn(move || {
                while !d.load(Ordering::Relaxed) {
                    if let Some(v) = s.read(1) {
                        assert_eq!(v, a);
                    }
                    if let Some(v) = s.read(2) {
                        assert_eq!(v, b);
                    }
                }
            }));
        }

        for _ in 0..2000 {
            slot.write(1, &v_a);
            slot.invalidate(2);
            slot.write(2, &v_b);
            slot.invalidate(1);
        }
        done.store(true, Ordering::Relaxed);
        for r in readers {
            r.join().unwrap();
        }
    }

    #[test]
    fn shape_number_consistent_and_decoupled() {
        let mut r1 = [0u32; 14];
        r1[0] = 3;
        r1[4] = 1024;
        let mut d1 = [0u32; 14];
        d1[1] = 4;
        let s1: Shape = (false, r1, d1);
        let mut r2 = r1;
        r2[4] = 2048;
        let s2: Shape = (true, r2, d1);

        let n1 = shape_number(s1).expect("shape 1 numbered");
        let n2 = shape_number(s2).expect("shape 2 numbered");
        assert_ne!(n1, n2);
        assert_eq!(shape_number(s1), Some(n1));
        assert_eq!(shape_number(s2), Some(n2));
        assert_eq!(shape_at(n1 as usize), Some(&s1));
        assert_eq!(shape_at(n2 as usize), Some(&s2));
    }
}
