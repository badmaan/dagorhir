//! Command allocators and command lists.
//!
//! The title's inlined code writes packets into a list only while its put
//! pointer is below a limit, and calls the list's method otherwise. Our
//! lists keep the pointer and every limit at zero, so every command reaches
//! the table as a call.
//!
//! Each list records onto a host command list as its methods are called
//! (decision 0007); draw state lives in `crate::draw`. Methods not
//! written yet log once with their caller, so a run lists what to do next.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::mem::offset_of;

use crate::object::{
    self, ALLOCATOR, E_INVALIDARG, HRESULT, Iid, LIST, Object, S_OK, Table, This, guid,
};
use crate::queue::Written;
use crate::resource::PAGEABLE_IIDS;

fn parse_opt_default_on(val: Option<&str>) -> bool {
    !val.is_some_and(|raw| matches!(raw.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no"))
}

/// Whether full RT/DS `DiscardResource` before full-surface clears is enabled
/// (`LARP_RENDERPASS_DISCARD`, default ON `=1`; set `0` to disable for A/B).
#[inline(always)]
pub(crate) fn renderpass_discard_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| parse_opt_default_on(std::env::var("LARP_RENDERPASS_DISCARD").ok().as_deref()))
}

/// Whether R-253 HiZ / depth-twin elision optimizations are enabled
/// (`LARP_HIZ_OPT`, default ON `=1`; set `0` to disable for A/B).
#[inline(always)]
pub(crate) const fn hiz_opt_enabled() -> bool {
    true
}

const ALLOCATOR_IIDS: [Iid; 4] = [
    guid(
        0x6102dee4,
        0xaf59,
        0x4b09,
        [0xb9, 0x99, 0xb4, 0x4d, 0x73, 0xf0, 0x9b, 0x24],
    ),
    PAGEABLE_IIDS[0],
    PAGEABLE_IIDS[1],
    PAGEABLE_IIDS[2],
];

/// The list interfaces up to `ID3D12GraphicsCommandList6` (the table has
/// all their slots): those whose ids are the same as on PC, the console's
/// own List5 and List6 (the title asks for List6), then the
/// device child's.
const LIST_IIDS: [Iid; 10] = [
    guid(
        0x7116d91c,
        0xe7e4,
        0x47ce,
        [0xb8, 0xc6, 0xec, 0x81, 0x68, 0xf4, 0x37, 0xe5],
    ),
    guid(
        0x5b160d0f,
        0xac1b,
        0x4185,
        [0x8b, 0xa8, 0xb3, 0xae, 0x42, 0xa5, 0xa4, 0x55],
    ),
    guid(
        0x553103fb,
        0x1fe7,
        0x4557,
        [0xbb, 0x38, 0x94, 0x6d, 0x7d, 0x0e, 0x7c, 0xa7],
    ),
    guid(
        0x38c3e585,
        0xff17,
        0x412c,
        [0x91, 0x50, 0x4f, 0xc6, 0xf9, 0xd7, 0x2a, 0x28],
    ),
    guid(
        0x6fda83a7,
        0xb84c,
        0x4e38,
        [0x9a, 0xc8, 0xc7, 0xbd, 0x22, 0x01, 0x6b, 0x3d],
    ),
    guid(
        0x8754318e,
        0xd3a9,
        0x4541,
        [0x98, 0xcf, 0x64, 0x5b, 0x50, 0xdc, 0x48, 0x74],
    ),
    guid(
        0x55050859,
        0x4024,
        0x474c,
        [0x98, 0xcf, 0x64, 0x5b, 0x51, 0xdc, 0x48, 0x74],
    ),
    guid(
        0xc3827890,
        0x4024,
        0x474c,
        [0x98, 0xcf, 0x64, 0x5b, 0x51, 0xdc, 0x48, 0x74],
    ),
    PAGEABLE_IIDS[1],
    PAGEABLE_IIDS[2],
];

#[repr(C)]
struct Allocator {
    object: Object,
    kind: u32,
}

/// The layout the title's inlined code reads.
#[repr(C)]
struct List {
    object: Object,
    kind: u32,
    /// The put pointer, then the plain, draw, API and unbiased API limits:
    /// all zero, so every inline check fails.
    put: [u64; 5],
    reserved: [u32; 64],
    /// State the inline code keeps for building packets; unused by us.
    graphics_root_headers: [u32; 128],
    compute_root_headers: [u32; 128],
    pipeline_shadow: [u32; 8],
    /// Newer titles' lists are larger: the title's state flush
    /// (title+0x32786) copies a pipeline's 32 bytes to +0x544..+0x564 and
    /// tests +0x548, so its layout runs past 0x560. Its size is unknown;
    /// this keeps our fields clear of whatever the title writes there.
    newer: [u32; 256],
    /// Ours, after the console layout: memory handed out by
    /// [`allocate_upload`], kept until the list is reset; the host list the
    /// calls record into (decision 0007), and the draw state the title set.
    /// Pre-faulted bump arena for [`allocate_upload`] blocks, recycled via
    /// [`IDLE_UPLOADS`] after submission completion.
    uploads: std::sync::Mutex<UploadSlab>,
    // Keep both large owners in their original allocations as they move
    // through Part, Detached, the idle pools and back into a recording.
    // Only the boxes move at submission, never their resources or slots.
    host: Option<Box<crate::host::HostList>>,
    state: std::sync::Mutex<Box<crate::draw::State>>,
    /// The parts of the recording before `host`, in order, each closed: the
    /// list is cut at its waits for memory values ([`cut`]).
    earlier: Vec<Part>,
    /// The waits recorded before the first work of `host`: the queue stands
    /// at them before it runs `host`.
    gate: Vec<ValueWait>,
    /// A submission took the host side since the title last reset the
    /// list; then whether what it took did work besides the title's
    /// pipeline syncs (`crate::host::HostList::untouched`).
    taken: std::sync::atomic::AtomicBool,
    worked: std::sync::atomic::AtomicBool,
    /// The title's waits for earlier work (pipeline sync 0x420) recorded
    /// since its last reset ([`sync_wait`]).
    syncs: std::sync::atomic::AtomicU32,
    /// Deferred recording ([`deferred`]): the title's calls kept as steps
    /// since the list was opened, the title objects they name, and whether
    /// a list thread has the list's steps to run ([`close`], [`finish`]).
    // Exclusive to the title recording between reset and close. The
    // recorder can only inspect batches moved into steps or tail.
    draft: std::cell::RefCell<Steps>,
    draft_size: usize,
    steps: std::sync::Mutex<Steps>,
    holds: std::sync::Mutex<Vec<Held>>,
    running: std::sync::atomic::AtomicBool,
    /// Written with exclusive access at reset, read throughout this recording.
    on_worker: bool,
    // The recording API is single-writer between Reset and Close. Only
    // immediate title commands can use this ownership, never a list worker.
    direct_state: bool,
    worker_scope: Option<&'static str>,
    stream_chunk: usize,
    recorder: crate::cardzones::Recorder,
    /// The first indirect command can trigger expensive driver work even
    /// on a hot PSO. Subsequent prefixes use the normal batch threshold.
    first_indirect: std::sync::atomic::AtomicBool,
    spare_steps: std::sync::Mutex<Steps>,
    /// Only written at close. Under RAN, either the prefix worker owns
    /// the tail or the closer sees idle and queues it normally.
    tail: std::sync::Mutex<Option<(Steps, Vec<Held>)>>,
}

impl Drop for List {
    fn drop(&mut self) {
        crate::dlssfg::discard_recording(std::ptr::from_ref(self).cast());
    }
}

/// One part of a title list cut at its waits: the waits the queue stands
/// at, then the host list that runs once they are met.
struct Part {
    waits: Vec<ValueWait>,
    host: Box<crate::host::HostList>,
}
const _: () = assert!(offset_of!(List, put) == 0x18);
const _: () = assert!(offset_of!(List, pipeline_shadow) + 32 == 0x560);

/// Runs `f` with the host list and draw state of a title list, if there
/// is a host GPU.
pub(crate) fn with_state(this: This, f: impl FnOnce(&crate::host::HostList, &mut crate::draw::State)) {
    let Some(list) = host_list(this) else { return };
    #[cfg(feature = "diagnostics")]
    let started = std::time::Instant::now();
    // SAFETY: the title passes one of our lists.
    let state = unsafe { &(*this.cast::<List>()).state };
    let mut state = crate::lock_zoned!(state, "lock wait: a list's state");
    state.mark_used();
    f(list, &mut state);
    #[cfg(feature = "diagnostics")]
    crate::copystat::recorded(started);
}

/// Deferred recording (`LARP_DEFERRED_LISTS=1`): the title's calls on a
/// list are kept as steps ([`record`]) and run by the layer's list threads
/// once the title closes the list ([`close`]); its submission waits for
/// them ([`finish`]). A title thread then spends on a list only the time to
/// note its calls, and the lists the title records one after another (the
/// lighting phase's twenty) are made side by side. What a step needs from
/// the title's call is taken at the call (arrays, the views a target
/// handle names, the thread's note of its last fill); a call that is not
/// kept as a step first runs the list's steps on the title's thread
/// ([`run_kept`]).
pub(crate) fn deferred() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_DEFERRED_LISTS").is_some_and(|v| v == "1"))
}

fn has_workers() -> bool {
    deferred() || crate::cardzones::lighting_lists()
}

#[inline]
fn on_worker(this: This) -> bool {
    // SAFETY: a title list has exclusive access at reset and the decision
    // is stable through close, worker execution and submission.
    !this.is_null() && unsafe { (*this.cast::<List>()).on_worker }
}

type Callback = Box<dyn FnOnce(This, &crate::host::HostList, &mut crate::draw::State)>;

/// Frequently recorded binding and draw operations. Their operands are
/// values captured at the title call, and execute in the original order;
/// the other API operations still carry their existing callbacks.
enum Step {
    Callback(Callback, u32),
    Table { compute: bool, slot: u32, handle: u64, layout: Option<u64> },
    View { compute: bool, slot: u32, address: u64, size: u64 },
    Constants { compute: bool, slot: u32, offset: u32, count: u8, words: [u32; 8] },
    Draw { vertices: u32, instances: u32, first: u32, first_instance: u32 },
    Indexed { indices: u32, instances: u32, first: u32, base: i32, first_instance: u32 },
    Mesh(u32),
    Dispatch { x: u32, y: u32, z: u32, threads: bool },
    Indirect(IndirectStep),
}

impl Step {
    fn label(&self) -> (&'static str, u32) {
        match self {
            Self::Callback(_, line) => ("callback", *line),
            Self::Table { .. } => ("table", 0),
            Self::View { .. } => ("view", 0),
            Self::Constants { .. } => ("constants", 0),
            Self::Draw { .. } => ("draw", 0),
            Self::Indexed { .. } => ("indexed", 0),
            Self::Mesh(_) => ("mesh", 0),
            Self::Dispatch { .. } => ("dispatch", 0),
            Self::Indirect(_) => ("indirect", 0),
        }
    }

    fn run(self, this: This, host: &crate::host::HostList, state: &mut crate::draw::State) {
        if let Self::Callback(callback, _) = self {
            callback(this, host, state);
            return;
        }
        state.mark_used();
        match self {
            Self::Table { compute, slot, handle, layout } => state.set_table_noted(compute, slot, handle, layout),
            Self::View { compute, slot, address, size } => state.set_view(compute, slot, address, size),
            Self::Constants { compute, slot, offset, count, words } => {
                state.set_constants(compute, slot, &words[..usize::from(count)], offset);
            }
            Self::Draw { vertices, instances, first, first_instance } => {
                state.draw(host, vertices, instances, first, first_instance);
            }
            Self::Indexed { indices, instances, first, base, first_instance } => {
                state.draw_indexed(host, indices, instances, first, base, first_instance);
            }
            Self::Mesh(x) => state.dispatch_mesh(host, x),
            Self::Dispatch { x, y, z, threads } => state.dispatch(host, x, y, z, threads),
            Self::Indirect(step) => step.run(host, state),
            Self::Callback(..) => unreachable!(),
        }
    }
}

fn packed_steps() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_PACKED_LIST_STEPS").is_none_or(|v| v == "1"))
}

/// Access just the draw state for one synchronous recording call. No
/// reference or guard may escape the call. Worker batches, direct drains
/// of those batches, external hooks and submission keep their locks.
#[inline(always)]
fn immediate_state(this: This, f: impl FnOnce(&mut crate::draw::State)) {
    // SAFETY: callers are recording a non-null list on the title thread.
    // Direct mode starts only at exclusive reset after joining old work.
    // Like the host command list itself, an open immediate recording is
    // exclusively owned by this caller. No deferred prefix or host-side
    // submission accesses its state. Borrow just this field, disjoint from
    // host and the command object's other fields, until this call returns.
    let raw = this.cast_mut().cast::<List>();
    if unsafe { (*raw).direct_state } {
        let state = unsafe { &mut (*raw).state };
        f(state.get_mut().unwrap_or_else(|e| e.into_inner()));
    } else {
        // SAFETY: same live list. All other paths keep mutual exclusion.
        let state = unsafe { &(*raw).state };
        let mut state = crate::lock_zoned!(state, "lock wait: a list's state");
        f(&mut state);
    }
}

fn record_packed(this: This, step: Step) {
    if this.is_null() {
        return;
    }
    // SAFETY: the title passes one of our lists.
    let raw = this.cast::<List>();
    let Some(host) = (unsafe { &(*raw).host }).as_ref() else { return };
    if on_worker(this) {
        // SAFETY: this list queues steps until close.
        append_step(unsafe { &*raw }, this, step);
    } else {
        immediate_state(this, |state| step.run(this, host, state));
    }
}

fn record_immediate_constants(this: This, compute: bool, slot: u32, offset: u32, values: &[u32]) {
    if this.is_null() {
        return;
    }
    // SAFETY: the title passes one of our lists.
    if unsafe { (*this.cast::<List>()).host.is_some() } {
        immediate_state(this, |state| {
            state.mark_used();
            state.set_constants(compute, slot, values, offset);
        });
    }
}

fn record_constants(this: This, compute: bool, slot: u32, offset: u32, values: &[u32]) {
    let packed = packed_steps();
    if packed && values.len() <= 8 {
        let mut words = [0; 8];
        words[..values.len()].copy_from_slice(values);
        record_packed(this, Step::Constants { compute, slot, offset, count: values.len() as u8, words });
    } else if packed && !on_worker(this) {
        // The immediate setter consumes the title's slice before returning.
        record_immediate_constants(this, compute, slot, offset, values);
    } else {
        let values = values.to_vec();
        record(this, move |_, _, state| state.set_constants(compute, slot, &values, offset));
    }
}

#[derive(Default)]
struct Steps(Vec<Step>);
// SAFETY: steps name title objects (held, [`hold`]) and memory of ours that
// the layer's threads use on the path without steps too; the list's locks
// and the queue's order their hand-over.
unsafe impl Send for Steps {}

/// A title object a deferred list's steps name, kept alive until they ran.
struct Held(This);
// SAFETY: a reference count, taken and given back on any thread.
unsafe impl Send for Held {}
impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: a live object, held: the third function of its table is
        // its Release.
        unsafe {
            let release: extern "system" fn(This) -> u32 = std::mem::transmute(*(*self.0).table().add(2));
            release(self.0);
        }
    }
}

/// Runs `f` on the list's host list and draw state as the list's next
/// step: at once, or kept for a list thread when recording is deferred.
#[track_caller]
pub(crate) fn record(this: This, f: impl FnOnce(This, &crate::host::HostList, &mut crate::draw::State) + 'static) {
    record_step(this, move |this, host, state| {
        state.mark_used();
        f(this, host, state);
    });
}

/// Queues a step that handles its own draw-state invalidation.
#[track_caller]
fn record_step(this: This, f: impl FnOnce(This, &crate::host::HostList, &mut crate::draw::State) + 'static) {
    if this.is_null() {
        return;
    }
    // SAFETY: the title passes one of our lists.
    let list = unsafe { &*this.cast::<List>() };
    let Some(host) = list.host.as_ref() else { return };
    if !list.on_worker {
        let mut state = crate::lock_zoned!(list.state, "lock wait: a list's state");
        f(this, host, &mut state);
        return;
    }
    append_step(list, this, Step::Callback(Box::new(f), std::panic::Location::caller().line()));
}

/// Keeps `object` alive until the list's steps have run.
fn hold(this: This, object: This) {
    if object.is_null() || !on_worker(this) {
        return;
    }
    crate::object::add_ref(object);
    // SAFETY: the title passes one of our lists.
    unsafe { &*this.cast::<List>() }.holds.lock().unwrap_or_else(|e| e.into_inner()).push(Held(object));
}

/// Runs the steps kept for the list here, now (before a call that is not
/// kept as a step, so that it lands after them).
#[track_caller]
fn run_kept(this: This) {
    if !on_worker(this) {
        return;
    }
    finish(this);
    // SAFETY: the title passes one of our lists.
    let list = unsafe { &*this.cast::<List>() };
    let Some(host) = list.host.as_ref() else { return };
    let mut steps = {
        let mut saved = list.steps.lock().unwrap_or_else(|e| e.into_inner());
        collect_draft(list, &mut saved);
        if saved.0.is_empty() {
            return;
        }
        std::mem::take(&mut saved.0)
    };
    let _zone = larp_tracy::zone!("list: kept steps run on the title's thread");
    _zone.value(u64::from(std::panic::Location::caller().line()));
    {
        let mut state = crate::lock_zoned!(list.state, "lock wait: a list's state");
        for step in steps.drain(..) {
            step.run(this, host, &mut state);
        }
    }
    if !deferred() {
        let mut saved = list.steps.lock().unwrap_or_else(|e| e.into_inner());
        if saved.0.is_empty() && saved.0.capacity() < steps.capacity() {
            saved.0 = steps;
        }
    }
}

/// The lists given to the list threads, with their steps and holds.
type Pending = std::sync::Mutex<std::collections::VecDeque<(usize, Steps, Vec<Held>)>>;
static GIVEN: Pending = std::sync::Mutex::new(std::collections::VecDeque::new());
static GIVEN_MOVED: std::sync::Condvar = std::sync::Condvar::new();
/// Told when a list thread has run a list's steps.
static RAN: std::sync::Mutex<()> = std::sync::Mutex::new(());
static RAN_MOVED: std::sync::Condvar = std::sync::Condvar::new();

// Never share the partial command buffer with the worker. Acquire the
// transport lock once per full chunk, plus direct drains and close.
fn draft_size(recorder: crate::cardzones::Recorder, chunk: usize) -> usize {
    use crate::cardzones::Recorder;
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if matches!(recorder, Recorder::Phase67 | Recorder::Phase69 | Recorder::Depth)
        && *ON.get_or_init(|| std::env::var_os("LARP_LIST_PRODUCER_BATCH").is_none_or(|v| v == "1"))
    {
        chunk
    } else {
        0
    }
}

fn collect_draft(list: &List, saved: &mut Steps) {
    if list.draft_size != 0 {
        let mut draft = list.draft.borrow_mut();
        if saved.0.is_empty() {
            std::mem::swap(&mut *draft, saved);
        } else {
            saved.0.append(&mut draft.0);
        }
    }
}

/// A single producer pushes each list in title order. At most one
/// prefix runs at once. Subsequent calls fill a separate vector while
/// that prefix executes. All title objects stay held through close.
/// Direct operations, waits, reset, release and submission all join the
/// outstanding prefix before accessing the underlying list.
fn append_step(list: &List, this: This, step: Step) {
    let launch = list.recorder == crate::cardzones::Recorder::Surf
        && matches!(step, Step::Indirect(_))
        && list.first_indirect.load(std::sync::atomic::Ordering::Relaxed);
    let mut saved = if list.draft_size != 0 {
        {
            let mut draft = list.draft.borrow_mut();
            draft.0.push(step);
            if draft.0.len() < list.draft_size {
                return;
            }
        }
        let mut saved = list.steps.lock().unwrap_or_else(|e| e.into_inner());
        collect_draft(list, &mut saved);
        saved
    } else {
        let mut saved = list.steps.lock().unwrap_or_else(|e| e.into_inner());
        saved.0.push(step);
        saved
    };
    if list.stream_chunk == 0 || (!launch && saved.0.len() < list.stream_chunk)
        || list.running.load(std::sync::atomic::Ordering::Acquire)
    {
        return;
    }
    if launch {
        list.first_indirect.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    let spare = std::mem::take(&mut *list.spare_steps.lock().unwrap_or_else(|e| e.into_inner()));
    let batch = std::mem::replace(&mut *saved, spare);
    drop(saved);
    enqueue(list, this, batch, Vec::new());
}

/// The last batch owns the holds even if the close itself went out
/// with a full prefix. Never let that batch overtake a running prefix.
fn give(this: This) {
    // SAFETY: an exclusively recorded list at close.
    let list = unsafe { &*this.cast::<List>() };
    let steps = {
        let mut saved = list.steps.lock().unwrap_or_else(|e| e.into_inner());
        collect_draft(list, &mut saved);
        std::mem::take(&mut *saved)
    };
    let holds = std::mem::take(&mut *list.holds.lock().unwrap_or_else(|e| e.into_inner()));
    if list.stream_chunk != 0 && list.running.load(std::sync::atomic::Ordering::Acquire) {
        static CHAIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if list.recorder != crate::cardzones::Recorder::Shared || *CHAIN.get_or_init(|| std::env::var_os("LARP_STREAM_CLOSE").is_some_and(|v| v == "1")) {
            let _ran = RAN.lock().unwrap_or_else(|e| e.into_inner());
            if list.running.load(std::sync::atomic::Ordering::Acquire) {
                let mut tail = list.tail.lock().unwrap_or_else(|e| e.into_inner());
                if tail.is_none() {
                    *tail = Some((steps, holds));
                    return;
                }
            }
        }
    }
    finish(this);
    enqueue(list, this, steps, holds);
}

/// Each private queue starts exactly one worker on first use. Keep the
/// queue address stable while producers and the worker hold references.
#[derive(Default)]
struct PrivateQueue {
    pending: Pending,
    moved: std::sync::Condvar,
    started: std::sync::OnceLock<bool>,
}

fn recorder_queue(recorder: crate::cardzones::Recorder) -> (&'static Pending, &'static std::sync::Condvar) {
    use crate::cardzones::Recorder;
    static QUEUES: std::sync::OnceLock<[PrivateQueue; 6]> = std::sync::OnceLock::new();
    let lane = match recorder {
        Recorder::Shared => None,
        Recorder::Phase67 => Some((0, "larp-phase67", "larp: phase 67")),
        Recorder::Phase69 => Some((1, "larp-phase69", "larp: phase 69")),
        Recorder::SceneEven => Some((2, "larp-scene0", "larp: scene 0")),
        Recorder::SceneOdd => Some((3, "larp-scene1", "larp: scene 1")),
        Recorder::Surf => Some((5, "larp-water", "larp: water")),
        Recorder::Depth => Some((4, "larp-depth", "larp: depth")),
    };
    if let Some((index, name, title)) = lane {
        let q = &QUEUES.get_or_init(Default::default)[index];
        if *q.started.get_or_init(|| {
            std::thread::Builder::new().name(name.into())
                .spawn(move || list_thread(&q.pending, &q.moved, title)).is_ok()
        }) {
            return (&q.pending, &q.moved);
        }
    }
    // Retain the shared queue as a fallback if the recorder failed to start.
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let workers = std::env::var("LARP_DEFERRED_WORKERS").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(3).clamp(1, 16);
        for i in 0..workers {
            std::thread::Builder::new().name(format!("larp-lists-{i}"))
                .spawn(|| list_thread(&GIVEN, &GIVEN_MOVED, "larp: lists")).expect("a list thread");
        }
    });
    (&GIVEN, &GIVEN_MOVED)
}

fn enqueue(list: &List, this: This, steps: Steps, holds: Vec<Held>) {
    let (queue, moved) = recorder_queue(list.recorder);
    list.running.store(true, std::sync::atomic::Ordering::Release);
    queue.lock().unwrap_or_else(|e| e.into_inner()).push_back((this as usize, steps, holds));
    moved.notify_one();
}

fn list_thread(queue: &'static Pending, moved: &'static std::sync::Condvar, name: &'static str) {
    #[cfg(windows)]
    // SAFETY: this thread's own priority.
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
    // A command list that the submitting thread is waiting on is itself
    // a recorder. Inherit the same placement hook as title recorders.
    if !deferred() && std::env::var_os("LARP_LIST_RECORDER_PLACEMENT").is_some_and(|v| v == "1") {
        record_thread();
    }
    larp_tracy::title_thread_name(name);
    loop {
        let (this, mut steps, mut holds) = {
            let mut given = queue.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(job) = given.pop_front() {
                    break job;
                }
                given = moved.wait(given).unwrap_or_else(|e| e.into_inner());
            }
        };
        let this = this as This;
        // SAFETY: the next producer batch has separate storage. All direct
        // host access, reset and release join this worker first.
        let list = unsafe { &*this.cast::<List>() };
        loop {
            if let Some(host) = list.host.as_ref() {
                let _zone = larp_tracy::zone!("list: steps run");
                _zone.value(steps.0.len() as u64);
                let mut state = crate::lock_zoned!(list.state, "lock wait: a list's state");
                let scope = if deferred() { None } else { crate::cardzones::title_records(list.worker_scope) };
                static PROFILE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                if *PROFILE.get_or_init(|| std::env::var_os("LARP_PROFILE_LIST_STEPS").is_some_and(|v| v == "1"))
                    && larp_tracy::connected()
                {
                    // A zone per command would dwarf the work. Attach only
                    // outliers to the enclosing replay, with its step index.
                    let start = std::time::Instant::now();
                    let mut last = start;
                    for (index, step) in steps.0.drain(..).enumerate() {
                        let (op, line) = step.label();
                        step.run(this, host, &mut state);
                        let now = std::time::Instant::now();
                        let elapsed = now.duration_since(last).as_micros();
                        if elapsed >= 100 {
                            let at = last.duration_since(start).as_micros();
                            let event = larp_tracy::zone!("list: slow command");
                            event.text(format_args!("op={op} line={line} index={index} start_us={at} duration_us={elapsed}"));
                            last = std::time::Instant::now();
                        } else {
                            last = now;
                        }
                    }
                } else {
                    for step in steps.0.drain(..) {
                        step.run(this, host, &mut state);
                    }
                }
                if !deferred() {
                    crate::cardzones::title_records(scope);
                }
            }
            holds.clear();
            if list.recorder != crate::cardzones::Recorder::Shared {
                // Swap a full producer batch straight into the same recorder.
                // At close give() empties steps under this lock before handing
                // off the tail with all holds. Neither can pass a stolen batch.
                let mut next = list.steps.lock().unwrap_or_else(|e| e.into_inner());
                if next.0.len() >= list.stream_chunk {
                    std::mem::swap(&mut steps, &mut *next);
                    continue;
                }
            }
            if list.stream_chunk != 0 {
                // The producer may already have accumulated another batch
                // and references. Never replace either of those buffers.
                let mut spare = list.spare_steps.lock().unwrap_or_else(|e| e.into_inner());
                if steps.0.capacity() > spare.0.capacity() {
                    *spare = steps;
                }
            } else if !deferred() {
                // Keep the allocation with the list while the title is still
                // excluded by running. No object or callback survives reuse.
                *list.steps.lock().unwrap_or_else(|e| e.into_inner()) = steps;
                *list.holds.lock().unwrap_or_else(|e| e.into_inner()) = holds;
            }
            let _ran = RAN.lock().unwrap_or_else(|e| e.into_inner());
            if list.stream_chunk != 0
                && let Some(next) = list.tail.lock().unwrap_or_else(|e| e.into_inner()).take()
            {
                // Still running. Waiters must see completion only after close.
                (steps, holds) = next;
                continue;
            }
            list.running.store(false, std::sync::atomic::Ordering::Release);
            break;
        }
        RAN_MOVED.notify_all();
    }
}

/// Waits until a list thread has run the list's steps, if it has them.
pub(crate) fn finish(this: This) {
    if !on_worker(this) {
        return;
    }
    // SAFETY: the title passes one of our lists.
    let list = unsafe { &*this.cast::<List>() };
    if !list.running.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let _zone = larp_tracy::zone!("list: wait for its list thread");
    let mut ran = RAN.lock().unwrap_or_else(|e| e.into_inner());
    while list.running.load(std::sync::atomic::Ordering::Acquire) {
        ran = RAN_MOVED.wait(ran).unwrap_or_else(|e| e.into_inner());
    }
}

/// [`finish`] for each of a submission's lists.
pub(crate) fn finish_all(lists: &[This]) {
    if has_workers() {
        lists.iter().for_each(|&l| finish(l));
    }
}

/// The submission of `lists` has run: each gives its descriptor tables'
/// slots back ([`crate::draw::State::tables_done`]). A list cut at waits
/// keeps them: its state goes with its last part.
pub(crate) fn tables_done(lists: &[This]) {
    for &this in lists {
        if this.is_null() {
            continue;
        }
        // SAFETY: the title passes our lists.
        let list = unsafe { &*this.cast::<List>() };
        if !waits_in(list) {
            let deferred = list.state.lock().unwrap_or_else(|e| e.into_inner()).tables_done_deferred();
            drop(deferred);
        }
    }
}

/// The host lists a title list was recorded into, as the addresses the
/// host knows them by: its earlier parts, then the one it records in.
#[cfg(feature = "diagnostics")]
pub(crate) fn host_parts(this: This) -> Vec<usize> {
    use windows::core::Interface;
    if this.is_null() {
        return Vec::new();
    }
    // SAFETY: the title passes one of our lists, closed: nothing records
    // into it.
    let list = unsafe { &*this.cast::<List>() };
    (list.earlier.iter().map(|p| p.host.as_ref()).chain(list.host.as_deref()))
        .map(|h| h.list.as_raw() as usize)
        .collect()
}

/// The host list behind a title list, if there is a host GPU. With
/// deferred recording, the list's kept steps run first ([`run_kept`]): what
/// the caller records lands after them.
#[track_caller]
pub(crate) fn host_list<'a>(this: This) -> Option<&'a crate::host::HostList> {
    if this.is_null() {
        return None;
    }
    run_kept(this);
    // SAFETY: the title passes one of our lists.
    unsafe { (*this.cast::<List>()).host.as_deref() }
}

/// All the host lists a closed title list was recorded into, in order: its
/// earlier parts (cut at its value writes and waits), then its current
/// one. For a submission that runs them at once, which takes only lists
/// without waits.
pub(crate) fn host_lists_of<'a>(this: This) -> Vec<&'a crate::host::HostList> {
    if this.is_null() {
        return Vec::new();
    }
    // SAFETY: the title passes one of our lists, closed: nothing records
    // into it.
    let list = unsafe { &*this.cast::<List>() };
    list.earlier.iter().map(|p| p.host.as_ref()).chain(list.host.as_deref()).collect()
}

/// Runs `f` on the host list and draw state of the title's list `this`, if it is one of
/// ours (its function table is ours) and has a host list: for work of the layer's that a
/// hooked call of the title records in the middle of the list (`crate::rt`).
pub(crate) fn with_recording<R>(
    this: This,
    f: impl FnOnce(&crate::host::HostList, &mut crate::draw::State) -> R,
) -> Option<R> {
    if this.is_null() {
        return None;
    }
    // SAFETY: the title passes a command list, ours or not: an object whose first field is
    // its function table.
    let table = unsafe { this.cast::<*const ()>().read() };
    if table != LIST_FUNCTIONS.0.as_ptr().cast() && table != NEWER_LIST_FUNCTIONS.0.as_ptr().cast() {
        return None;
    }
    run_kept(this);
    // SAFETY: one of our lists, by its table.
    let list = unsafe { &*this.cast::<List>() };
    let host = list.host.as_ref()?;
    let mut state = list.state.lock().unwrap_or_else(|e| e.into_inner());
    state.mark_used();
    Some(f(host, &mut state))
}

/// The host side of a submitted list, taken from it: a queue that waits
/// for a fence runs it later, and the title may reset the list meanwhile.
/// With it go the upload memory and the dynamic descriptor slots its
/// commands name, kept until it has run.
const UPLOAD_SLAB_MIN_CHUNK: usize = 64 << 10;
const UPLOAD_SLAB_MAX_KEEP: usize = 4 << 20;

#[derive(Default)]
struct UploadSlab {
    arena: crate::arena::FrameBumpArena,
}

impl UploadSlab {
    #[inline(always)]
    fn effective_min_chunk() -> usize {
        if crate::arena::r423_arena_opt_enabled() {
            crate::arena::R423_UPLOAD_MIN_CHUNK
        } else {
            UPLOAD_SLAB_MIN_CHUNK
        }
    }

    #[inline(always)]
    fn effective_max_keep() -> usize {
        if crate::arena::r423_arena_opt_enabled() {
            crate::arena::R423_UPLOAD_MAX_KEEP
        } else {
            UPLOAD_SLAB_MAX_KEEP
        }
    }

    #[inline(always)]
    fn has_chunks(&self) -> bool {
        self.arena.has_chunks()
    }

    #[inline(always)]
    fn alloc(&mut self, size: usize, align: usize) -> *mut u8 {
        let r423 = crate::arena::r423_arena_opt_enabled();
        self.arena.alloc_with_stagger(size, align, 0, Self::effective_min_chunk(), r423)
    }

    #[inline(always)]
    fn clear_for_reuse(&mut self) {
        self.arena.clear_for_reuse(Self::effective_max_keep());
    }
}

static IDLE_UPLOADS: std::sync::Mutex<Vec<UploadSlab>> = std::sync::Mutex::new(Vec::new());

fn take_spare_uploads() -> UploadSlab {
    IDLE_UPLOADS.lock().unwrap_or_else(|e| e.into_inner()).pop().unwrap_or_default()
}

fn recycle_uploads(mut slab: UploadSlab) {
    if !slab.has_chunks() {
        return;
    }
    slab.clear_for_reuse();
    if !slab.has_chunks() {
        return;
    }
    let mut pool = IDLE_UPLOADS.lock().unwrap_or_else(|e| e.into_inner());
    if pool.len() < IDLE_MOST.0 {
        pool.push(slab);
    }
}

pub(crate) struct Detached {
    host: Box<crate::host::HostList>,
    _uploads: UploadSlab,
    /// The recording's draw state; none with an earlier part of a list cut
    /// at waits (the state goes with the list's last part).
    _state: Option<Box<crate::draw::State>>,
}

impl Detached {
    pub(crate) fn host(&self) -> &crate::host::HostList {
        &self.host
    }
}

/// A host list that has run and waits to be used again, and the bytes of
/// upload memory it keeps.
struct Idle(Box<crate::host::HostList>, u64);

// SAFETY: D3D12 objects are free-threaded, and an idle list is touched by
// nobody until it is taken out again.
unsafe impl Send for Idle {}

/// Host lists that have run, given back (`crate::host::HostList::release`:
/// closed, holding no allocator): the host side of a list a queue held, or
/// of a part of a list cut at a wait, is taken from the title's list at its
/// submission, and the title's list needs another. Each was made new and
/// thrown away after its run: a hundred a frame in gameplay, each two
/// command allocators and two lists, and for four in ten a budget and an
/// argument buffer (one run: "104 host lists made 21.2 ms" a frame, and the
/// graphics kernel's time to free them).
static IDLE: std::sync::Mutex<(Vec<Idle>, u64)> = std::sync::Mutex::new((Vec::new(), 0));

/// The most host lists kept idle, and the most upload memory they may keep
/// between them (a list keeps no scratch chunks over a reset). The count is
/// above what a frame's flights hold at once, not a budget: a list dropped
/// here is made again at the next need, with its prelude's list and its
/// budget and argument buffers, and on Microsoft's runtime each
/// of those is an allocation of the graphics kernel's own, mapped into the
/// card's address space and unmapped again (one run, native Windows, at
/// 128: 45 host lists made a frame, 250 allocations a second, the card
/// running packets 8% of the time; under vkd3d-proton they are pieces of
/// larger allocations and 7 lists a frame were made).
const IDLE_MOST: (usize, u64) = (1024, 256 << 20);

/// Draw states of lists that have run, cleared (`State::clear`), for the
/// title's lists whose state goes with their submission ([`detach`]): a
/// state taken new there grew its vectors and maps again in every
/// recording. At most [`IDLE_MOST`]'s count of them.
#[allow(clippy::vec_box, reason = "the pool recycles allocations across submissions")]
static SPARE_STATES: std::sync::Mutex<Vec<Box<crate::draw::State>>> = std::sync::Mutex::new(Vec::new());

/// A cleared draw state ([`SPARE_STATES`]), or a new one.
fn spare_state() -> Box<crate::draw::State> {
    SPARE_STATES.lock().unwrap_or_else(|e| e.into_inner()).pop().unwrap_or_default()
}

/// A host list that has run and was given back ([`IDLE`]), if one is kept.
fn idle_list() -> Option<Box<crate::host::HostList>> {
    let mut idle = IDLE.lock().unwrap_or_else(|e| e.into_inner());
    let Idle(list, bytes) = idle.0.pop()?;
    idle.1 -= bytes;
    Some(list)
}

/// A host list open for recording on one of this thread's allocators (for
/// the part after a cut): one that has run, or a new one.
fn fresh_list() -> Option<Box<crate::host::HostList>> {
    match idle_list() {
        Some(list) => {
            list.open();
            Some(list)
        }
        None => crate::host::host().and_then(|h| h.new_list().ok().map(Box::new)),
    }
}

/// A closed host list on no allocator, for a title list whose host side a
/// submission takes: the title's next call on its list is a reset, which
/// opens it on the thread that records ([`reset`]). One that has run, or a
/// new one.
fn spare_list() -> Option<Box<crate::host::HostList>> {
    idle_list().or_else(|| crate::host::host().and_then(|h| h.new_closed_list().ok().map(Box::new)))
}

/// The host sides of lists whose submission has run (submissions are
/// waited for; `ran` names the ones it ran, by their place in `lists`):
/// what they held is let go, as before, and the host lists are given back
/// (their allocators with them) and kept for [`fresh_list`] and
/// [`spare_list`].
pub(crate) fn recycle(lists: Vec<Detached>, ran: &[usize]) {
    if crate::perf_flags::opt_list_reuse() {
        let mut states = Vec::with_capacity(lists.len());
        let mut to_idle = Vec::with_capacity(lists.len());
        let idle_len = IDLE.lock().unwrap_or_else(|e| e.into_inner()).0.len();
        let mut projected = idle_len;
        for (i, Detached { host, _uploads, _state }) in lists.into_iter().enumerate() {
            if let Some(mut state) = _state {
                state.clear_for_recycle();
                states.push(state);
            }
            recycle_uploads(_uploads);
            if !ran.contains(&i) {
                #[cfg(feature = "diagnostics")]
                crate::copystat::add(crate::copystat::C::HostListsNotRun, 1);
                continue;
            }
            if projected >= IDLE_MOST.0 {
                #[cfg(feature = "diagnostics")]
                crate::copystat::add(crate::copystat::C::HostListsOver, 1);
                continue;
            }
            host.release();
            let bytes = host.scratch_kept();
            to_idle.push((host, bytes));
            projected += 1;
        }
        if !states.is_empty() {
            let mut spare = SPARE_STATES.lock().unwrap_or_else(|e| e.into_inner());
            for state in states {
                if spare.len() < IDLE_MOST.0 {
                    spare.push(state);
                } else {
                    break;
                }
            }
        }
        if !to_idle.is_empty() {
            let mut idle = IDLE.lock().unwrap_or_else(|e| e.into_inner());
            for (host, bytes) in to_idle {
                if idle.0.len() < IDLE_MOST.0 && idle.1 + bytes <= IDLE_MOST.1 {
                    idle.0.push(Idle(host, bytes));
                    idle.1 += bytes;
                } else {
                    #[cfg(feature = "diagnostics")]
                    crate::copystat::add(crate::copystat::C::HostListsOver, 1);
                }
            }
        }
        return;
    }
    for (i, Detached { host, _uploads, _state }) in lists.into_iter().enumerate() {
        // The descriptor slots and the upload memory its commands named
        // (the state cleared as dropping it did, and kept for another).
        if let Some(mut state) = _state {
            state.clear_for_recycle();
            let mut spare = SPARE_STATES.lock().unwrap_or_else(|e| e.into_inner());
            if spare.len() < IDLE_MOST.0 {
                spare.push(state);
            }
        }
        recycle_uploads(_uploads);
        if !ran.contains(&i) {
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::HostListsNotRun, 1);
            continue;
        }
        if IDLE.lock().unwrap_or_else(|e| e.into_inner()).0.len() >= IDLE_MOST.0 {
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::HostListsOver, 1);
            continue;
        }
        // As the title's reset does: what the list kept for its commands
        // goes; and its allocators' leases.
        host.release();
        let bytes = host.scratch_kept();
        let mut idle = IDLE.lock().unwrap_or_else(|e| e.into_inner());
        if idle.0.len() < IDLE_MOST.0 && idle.1 + bytes <= IDLE_MOST.1 {
            idle.0.push(Idle(host, bytes));
            idle.1 += bytes;
        } else {
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::HostListsOver, 1);
        }
    }
}

/// A wait for a memory value recorded into list `this`: the list is cut
/// there (`crate::queue`). On the console the queue runs the
/// list up to the wait, stands there until the value is in memory, and
/// runs on; the list's bottom-of-pipe writes before the wait are done by
/// then, and other queues may be waiting for exactly those. So the
/// recording is cut here: the host list so far is closed and kept as a
/// part of its own ([`Part`]), the title's calls record into a new host
/// list from here on, and the wait stands before that one. A submission
/// then gives the queue the parts in order ([`detach_parts`]).
///
/// A wait before any work (the first call after a reset, or a wait right
/// after another) cuts nothing: it joins the waits before the current
/// host list.
///
/// The host list after a wait begins with no barrier: what another queue
/// wrote before the value, ordered on the console by the signal and the
/// wait alone, ran in an earlier `ExecuteCommandLists` call, whose
/// completion orders it (`crate::barriers`, the module header).
///
/// A bottom-of-pipe value write that a queue may wait for ends its host
/// list too ([`end_at_write`]), so that a waiter goes behind what was
/// recorded before the write and nothing after it.
fn cut(this: This, wait: ValueWait) {
    waited_at(&wait);
    if this.is_null() {
        return;
    }
    run_kept(this);
    // SAFETY: the title passes one of our lists; a list is recorded by one
    // thread at a time and is not submitted while it records.
    let list = unsafe { &mut *this.cast_mut().cast::<List>() };
    let Some(current) = list.host.as_ref() else {
        return;
    };
    if current.untouched() {
        list.gate.push(wait);
        return;
    }
    let Some(fresh) = fresh_list() else {
        // shortcut: without a new host list the wait stands before the part
        // it was recorded in.
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::warn!("command lists: no host list for the part after a wait; the wait moves to the part's start (said once)"));
        list.gate.push(wait);
        return;
    };
    // The title's queries open here go on in the next part.
    let open = crate::query::hand_over(current);
    current.close();
    static CUTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if CUTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 4 {
        tracing::debug!(parts = list.earlier.len() + 2, "command lists: a list is cut at a wait for a memory value");
    }
    if let Some(done) = list.host.replace(fresh) {
        let waits = std::mem::replace(&mut list.gate, vec![wait]);
        list.earlier.push(Part { waits, host: done });
    }
    // What the title set so far, on the new host list.
    if let Some(host) = list.host.as_ref() {
        list.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .replay(host);
        crate::query::take_over(host, open);
    }
}

/// The memory value waits have named, as the 8-byte words they read: a
/// bottom-of-pipe value write into one of them ends its host list
/// ([`end_at_write`]). The title waits for values in slots it keeps for
/// the purpose and writes them every frame (its cross-queue fences), so a
/// slot is named by the first frame's waits; a write into a slot no wait
/// has named yet counts when its flight has run, later than its place,
/// never earlier.
static WAITED: std::sync::Mutex<Option<std::collections::HashSet<u64>>> = std::sync::Mutex::new(None);

/// Notes the memory `wait` reads ([`WAITED`]).
fn waited_at(wait: &ValueWait) {
    let (address, bytes) = wait.place();
    if address == 0 {
        return;
    }
    let mut waited = WAITED.lock().unwrap_or_else(|e| e.into_inner());
    let words = waited.get_or_insert_with(Default::default);
    for word in (address as u64 & !7..address as u64 + bytes as u64).step_by(8) {
        words.insert(word);
    }
}

/// Whether a value wait has named any of the `bytes` at `address`
/// ([`WAITED`]).
fn waited(address: u64, bytes: usize) -> bool {
    let waited = WAITED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(words) = waited.as_ref() else {
        return false;
    };
    (address & !7..address + bytes as u64).step_by(8).any(|word| words.contains(&word))
}

/// A bottom-of-pipe value write into memory a value wait has named
/// ([`WAITED`]), recorded into list `this`: on the console it is made when
/// the work recorded before it in the queue has run, and a queue waiting
/// for it goes on from there, while the work recorded after it runs on.
/// So the host list so far takes the write as its last thing, is closed
/// and kept as a part of its own ([`Part`], with no wait before the part
/// after it), and the title's calls record into a new host list from here
/// on, which takes what the title set so far, as at a wait ([`cut`]). The
/// submission sends the lists in groups, a fence signal behind each list
/// that ends at such a write (`crate::host::Host::submit`), and a queue
/// waiting for the value goes behind that signal.
///
/// With nothing recorded since a part that ended at a write, and no wait
/// between, the write joins that part: nothing lies between the two
/// places. Without a new host list the write stays in the host list it was
/// recorded in and counts when that one has run (said once, counted).
fn end_at_write(this: This, address: u64, what: Written, bytes: usize) {
    use crate::queues::{WRITE_ENDED, WRITE_JOINED, WRITE_NO_LIST, write};
    run_kept(this);
    // SAFETY: the title passes one of our lists; a list is recorded by one
    // thread at a time and is not submitted while it records.
    let list = unsafe { &mut *this.cast_mut().cast::<List>() };
    let Some(current) = list.host.as_ref() else {
        return;
    };
    if list.gate.is_empty()
        && current.untouched()
        && let Some(last) = list.earlier.last()
        && last.host.ends_at_write()
    {
        defer_write_on(&last.host, address, what, bytes);
        write(WRITE_JOINED);
        return;
    }
    defer_write_on(current, address, what, bytes);
    let Some(fresh) = fresh_list() else {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            tracing::warn!(
                "command lists: no host list for the part after a bottom-of-pipe write; it counts when its list has run \
                 (said once)"
            )
        });
        write(WRITE_NO_LIST);
        return;
    };
    // The title's queries open here go on in the next part.
    let open = crate::query::hand_over(current);
    current.end_at_write();
    current.close();
    static ENDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if ENDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 4 {
        tracing::debug!(
            parts = list.earlier.len() + 2,
            address = format_args!("{address:#x}"),
            "command lists: a host list ends at a bottom-of-pipe write a queue may wait for"
        );
    }
    if let Some(done) = list.host.replace(fresh) {
        let waits = std::mem::take(&mut list.gate);
        list.earlier.push(Part { waits, host: done });
    }
    // What the title set so far, on the new host list.
    if let Some(host) = list.host.as_ref() {
        list.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .replay(host);
        crate::query::take_over(host, open);
    }
    write(WRITE_ENDED);
}

/// Whether title list `list` recorded a wait for a memory value: then a
/// submission gives it to its queue part by part ([`detach_parts`]).
fn waits_in(list: &List) -> bool {
    !list.gate.is_empty() || list.earlier.iter().any(|p| !p.waits.is_empty())
}

/// Whether list `this` recorded a wait for a memory value (with waits cut
/// into lists).
pub(crate) fn cut_list(this: This) -> bool {
    if this.is_null() {
        return false;
    }
    // SAFETY: one of our lists, closed and submitted: nothing records
    // into it.
    waits_in(unsafe { &*this.cast::<List>() })
}

/// What a queue is given for submitted lists that were cut at their waits:
/// the waits it stands at, the host lists it runs once they are met, and
/// the order those run in.
pub(crate) type Parts = Vec<(Vec<ValueWait>, Vec<Detached>, Vec<usize>)>;

/// Takes the host sides of the submitted `lists`, part by part ([`cut`]),
/// and leaves each list a closed host list for its next reset, as
/// [`detach`] does. What comes back is in the order the queue runs it: a
/// new entry starts at every part that has waits; host lists without
/// waits join the entry before them. The list's upload memory and draw
/// state (its dynamic descriptor slots) go with its last part, which runs
/// last.
/// shortcut: a list the submission names a second time runs again only if
/// it has no wait and its host lists are in the entry being filled;
/// otherwise the second naming is dropped (logged once).
struct DetachScratch {
    seen_parts: Vec<(This, Option<(usize, usize, usize)>)>,
    seen_plain: Vec<(This, usize, usize)>,
    places_buf: Vec<usize>,
    pieces: Vec<(Vec<ValueWait>, Detached)>,
}

impl Default for DetachScratch {
    fn default() -> Self {
        Self {
            seen_parts: Vec::new(),
            seen_plain: Vec::new(),
            places_buf: Vec::new(),
            pieces: Vec::new(),
        }
    }
}

thread_local! {
    static TLS_DETACH: std::cell::RefCell<Option<DetachScratch>> = const { std::cell::RefCell::new(None) };
}

/// RAII guard for TLS [`DetachScratch`] (R-423 `5f0162d` soundness fix:
/// guarantees scratch vectors are cleared and returned even on panic).
struct DetachGuard {
    scratch: DetachScratch,
}

impl DetachGuard {
    fn take() -> Self {
        let mut scratch = TLS_DETACH
            .with(|cell| cell.borrow_mut().take())
            .unwrap_or_default();
        scratch.seen_parts.clear();
        scratch.seen_plain.clear();
        scratch.places_buf.clear();
        scratch.pieces.clear();
        Self { scratch }
    }
}

impl Drop for DetachGuard {
    fn drop(&mut self) {
        self.scratch.seen_parts.clear();
        self.scratch.seen_plain.clear();
        self.scratch.places_buf.clear();
        self.scratch.pieces.clear();
        let taken = std::mem::take(&mut self.scratch);
        let _ = TLS_DETACH.try_with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                *slot = Some(taken);
            }
        });
    }
}

pub(crate) fn detach_parts(lists: &[This]) -> Parts {
    let mut parts: Parts = vec![(Vec::new(), Vec::new(), Vec::new())];
    let mut guard = DetachGuard::take();
    let DetachScratch { seen_parts: seen, places_buf, pieces, .. } = &mut guard.scratch;
    for &this in lists {
        if this.is_null() {
            continue;
        }
        if let Some((_, at)) = seen.iter().find(|(t, _)| *t == this) {
            match *at {
                Some((entry, p_start, p_end)) if entry + 1 == parts.len() => {
                    parts[entry].2.extend_from_slice(&places_buf[p_start..p_end]);
                }
                _ => {
                    static ONCE: std::sync::Once = std::sync::Once::new();
                    ONCE.call_once(|| {
                        tracing::warn!(
                            "command lists: a list named twice by a submission that waits for memory values runs once \
                             (said once)"
                        )
                    });
                }
            }
            continue;
        }
        let Some(fresh) = spare_list() else {
            continue;
        };
        // SAFETY: one of our lists, closed and submitted: nothing records
        // into it until the title resets it.
        let list = unsafe { &mut *this.cast_mut().cast::<List>() };
        let Some(host) = list.host.replace(fresh) else {
            continue;
        };
        taking(list, list.earlier.first().map_or(&host, |part| &part.host));
        let earlier = std::mem::take(&mut list.earlier);
        let gate = std::mem::take(&mut list.gate);
        let uploads = {
            let mut u = list.uploads.lock().unwrap_or_else(|e| e.into_inner());
            if u.has_chunks() {
                std::mem::replace(&mut *u, take_spare_uploads())
            } else {
                UploadSlab::default()
            }
        };
        let spare = spare_state();
        let state = std::mem::replace(list.state.get_mut().unwrap_or_else(|e| e.into_inner()), spare);
        let single = gate.is_empty() && earlier.iter().all(|part| part.waits.is_empty());
        pieces.clear();
        for part in earlier {
            pieces.push((
                part.waits,
                Detached {
                    host: part.host,
                    _uploads: UploadSlab::default(),
                    _state: None,
                },
            ));
        }
        pieces.push((
            gate,
            Detached {
                host,
                _uploads: uploads,
                _state: Some(state),
            },
        ));
        let p_start = places_buf.len();
        for (waits, detached) in pieces.drain(..) {
            if !waits.is_empty() {
                parts.push((waits, Vec::new(), Vec::new()));
            }
            let entry = parts.len() - 1;
            let (_, taken, order) = &mut parts[entry];
            let place = taken.len();
            order.push(place);
            taken.push(detached);
            places_buf.push(place);
        }
        let p_end = places_buf.len();
        seen.push((this, single.then(|| (parts.len() - 1, p_start, p_end))));
    }
    // (The first entry is empty if the first list begins with a wait.)
    parts.retain(|(_, taken, _)| !taken.is_empty());
    parts
}

/// A submission takes `host`, the first host list of title list `list`:
/// it is told what the title's list holds that the host lists do not show
/// ([`crate::host::Repeat`]). A list submitted again with no reset since
/// (the title's setup lists, recorded once) has a host side given back by
/// then, holding nothing (it is not run): what its first submission ran is
/// not run again, but its pipeline syncs are ([`crate::host::Host`]'s
/// submission).
fn taking(list: &List, host: &crate::host::HostList) {
    use std::sync::atomic::Ordering::Relaxed;
    let again = list.taken.swap(true, Relaxed);
    if !again {
        list.worked.store(!host.untouched(), Relaxed);
    }
    host.mark(crate::host::Repeat {
        syncs: list.syncs.load(Relaxed) > 0,
        again,
        worked: again && list.worked.load(Relaxed),
    });
}

/// Takes the host sides of submitted lists without waits for memory values
/// (each once, however often the submission names it) and leaves each list
/// a closed host list for its next reset ([`spare_list`]): what was taken,
/// and which of them run in what order. A list cut at its bottom-of-pipe
/// writes ([`end_at_write`]) gives its parts in order, its upload memory and
/// draw state going with the last.
pub(crate) fn detach(lists: &[This]) -> (Vec<Detached>, Vec<usize>) {
    let mut taken: Vec<Detached> = Vec::with_capacity(lists.len());
    let mut order = Vec::with_capacity(lists.len());
    let mut guard = DetachGuard::take();
    let DetachScratch { seen_plain: seen, places_buf, .. } = &mut guard.scratch;
    for &this in lists {
        if this.is_null() {
            continue;
        }
        if let Some(&(_, p_start, p_end)) = seen.iter().find(|(t, _, _)| *t == this) {
            order.extend_from_slice(&places_buf[p_start..p_end]);
            continue;
        }
        let Some(fresh) = spare_list() else {
            continue;
        };
        // SAFETY: one of our lists, closed and submitted: nothing records
        // into it until the title resets it.
        let list = unsafe { &mut *this.cast_mut().cast::<List>() };
        let Some(host) = list.host.replace(fresh) else {
            continue;
        };
        taking(list, list.earlier.first().map_or(&host, |part| &part.host));
        let earlier = std::mem::take(&mut list.earlier);
        let uploads = {
            let mut u = list.uploads.lock().unwrap_or_else(|e| e.into_inner());
            if u.has_chunks() {
                std::mem::replace(&mut *u, take_spare_uploads())
            } else {
                UploadSlab::default()
            }
        };
        let spare = spare_state();
        let state = std::mem::replace(list.state.get_mut().unwrap_or_else(|e| e.into_inner()), spare);
        let p_start = places_buf.len();
        for part in earlier {
            let p = taken.len();
            places_buf.push(p);
            order.push(p);
            taken.push(Detached {
                host: part.host,
                _uploads: UploadSlab::default(),
                _state: None,
            });
        }
        let p = taken.len();
        places_buf.push(p);
        order.push(p);
        taken.push(Detached {
            host,
            _uploads: uploads,
            _state: Some(state),
        });
        let p_end = places_buf.len();
        seen.push((this, p_start, p_end));
    }
    (taken, order)
}

pub(crate) extern "system" fn create_allocator(
    _: This,
    kind: u32,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    let allocator = Box::new(Allocator {
        object: Object::new(&ALLOCATOR_FUNCTIONS),
        kind,
    });
    object::hand_out(ALLOCATOR, allocator, iid, &ALLOCATOR_IIDS, out)
}

/// Lists start open, as in D3D12.
pub(crate) extern "system" fn create_list(
    _: This,
    _nodes: u32,
    kind: u32,
    allocator: This,
    pipeline: This,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    new_list(kind, allocator, pipeline, iid, out)
}

/// The console's list creation: type, flags, node mask and barrier batch
/// size in a description.
#[repr(C)]
#[derive(Debug)]
pub(crate) struct ListDesc {
    kind: u32,
    flags: u32,
    nodes: u32,
    barrier_batch: u32,
}

pub(crate) extern "system" fn create_list_x(
    _: This,
    desc: *const ListDesc,
    allocator: This,
    pipeline: This,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    // SAFETY: the title passes a description (null is tolerated).
    let Some(desc) = (unsafe { desc.as_ref() }) else {
        return E_INVALIDARG;
    };
    tracing::debug!(?desc, "command lists: console command list made");
    new_list(desc.kind, allocator, pipeline, iid, out)
}

/// `pipeline` is the list's initial pipeline (null: none), bound until the
/// title sets another, as after a reset.
fn new_list(
    kind: u32,
    allocator: This,
    pipeline: This,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    if allocator.is_null() {
        return E_INVALIDARG;
    }
    tracing::debug!(kind, "command lists: made");
    let list = Box::new(List {
        object: if crate::device::newer() {
            Object::new(&NEWER_LIST_FUNCTIONS)
        } else {
            Object::new(&LIST_FUNCTIONS)
        },
        kind,
        put: [0; 5],
        reserved: [0; 64],
        graphics_root_headers: [0; 128],
        compute_root_headers: [0; 128],
        pipeline_shadow: [0; 8],
        newer: [0; 256],
        uploads: Default::default(),
        host: crate::host::host().and_then(|h| match if deferred() { h.new_closed_list() } else { h.new_list() } {
            Ok(list) => Some(Box::new(list)),
            Err(e) => {
                tracing::warn!(error = %e, "command lists: no host command list");
                None
            }
        }),
        state: {
            let mut state = crate::draw::State::default();
            state.set_pipeline(pipeline);
            std::sync::Mutex::new(Box::new(state))
        },
        earlier: Vec::new(),
        gate: Vec::new(),
        taken: std::sync::atomic::AtomicBool::new(false),
        worked: std::sync::atomic::AtomicBool::new(false),
        syncs: std::sync::atomic::AtomicU32::new(0),
        draft: std::cell::RefCell::default(),
        draft_size: 0,
        steps: std::sync::Mutex::new(Steps(if deferred() {
            vec![Step::Callback(Box::new(|_, host, _| host.open()), 0)]
        } else {
            Vec::new()
        })),
        holds: std::sync::Mutex::new(Vec::new()),
        running: std::sync::atomic::AtomicBool::new(false),
        on_worker: deferred(),
        direct_state: false,
        worker_scope: None,
        stream_chunk: 0,
        recorder: crate::cardzones::Recorder::Shared,
        first_indirect: std::sync::atomic::AtomicBool::new(false),
        spare_steps: std::sync::Mutex::new(Steps::default()),
        tail: std::sync::Mutex::new(None),
    });
    object::hand_out(LIST, list, iid, &LIST_IIDS, out)
}

extern "system" fn allocator_query(this: This, iid: *const Iid, out: *mut This) -> HRESULT {
    let found = object::is(iid, &ALLOCATOR_IIDS).then_some(this);
    object::answer(ALLOCATOR, iid, found, out)
}
extern "system" fn allocator_release(this: This) -> u32 {
    object::release_boxed::<Allocator>(this)
}
/// Nothing is recorded, so there is nothing to free.
extern "system" fn allocator_reset(_: This) -> HRESULT {
    S_OK
}

extern "system" fn list_query(this: This, iid: *const Iid, out: *mut This) -> HRESULT {
    object::answer(LIST, iid, object::is(iid, &LIST_IIDS).then_some(this), out)
}
extern "system" fn list_release(this: This) -> u32 {
    object::release_boxed_held::<List, ()>(this, || finish(this))
}
extern "system" fn list_type(this: This) -> u32 {
    // SAFETY: `this` is one of our lists.
    unsafe { (*this.cast::<List>()).kind }
}
extern "system" fn close(this: This) -> HRESULT {
    let _zone = larp_tracy::zone!("list: close");
    let _spike_list = crate::host::spike_diag_timer_list_rec();
    record(this, |_, host, _| {
        crate::descriptor::host::clear_list_memo(std::ptr::from_ref(host) as usize);
        host.close();
    });
    if on_worker(this) {
        give(this);
    } else if !this.is_null() {
        // SAFETY: close ends the exclusive immediate recording. A closed
        // list is subsequently accessed through the normal locked path.
        unsafe { (*this.cast_mut().cast::<List>()).direct_state = false };
    }
    S_OK
}
/// Run once on each thread at its first list reset, so `larp-hle` placement can
/// set the priority of the title's recording threads.
static ON_RECORD_THREAD: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// Sets what runs on each thread at its first list reset.
pub fn on_record_thread(hook: fn()) {
    let _ = ON_RECORD_THREAD.set(hook);
}

#[inline]
fn record_thread() {
    thread_local! {
        static SEEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if !SEEN.with(|s| s.replace(true))
        && let Some(hook) = ON_RECORD_THREAD.get()
    {
        hook();
    }
}

extern "system" fn reset(this: This, allocator: This, pipeline: This) -> HRESULT {
    if allocator.is_null() {
        return E_INVALIDARG;
    }
    record_thread();
    larp_tracy::title_thread_name("title: records lists");
    let _zone = larp_tracy::zone!("list: reset");
    crate::host::spike_watch_register_producer();
    let _spike_list = crate::host::spike_diag_timer_list_rec();
    {
        let _zone = larp_tracy::zone!("list: discard frame generation recording");
        crate::dlssfg::discard_recording(this);
    }
    if on_worker(this) {
        let _zone = larp_tracy::zone!("list: discard deferred recording");
        // A recording the title dropped unclosed is not made.
        finish(this);
        // SAFETY: the title passes one of our lists.
        let list = unsafe { &*this.cast::<List>() };
        if list.draft_size != 0 {
            let abandoned = std::mem::take(&mut *list.draft.borrow_mut());
            drop(abandoned);
        }
        let discard = |steps: &mut Steps| (!steps.0.is_empty()).then(|| std::mem::take(steps));
        let steps = discard(&mut list.steps.lock().unwrap_or_else(|e| e.into_inner()));
        let holds = {
            let mut held = list.holds.lock().unwrap_or_else(|e| e.into_inner());
            (!held.is_empty()).then(|| std::mem::take(&mut *held))
        };
        drop((steps, holds));
    }
    // Every submission of the list has run (submissions are waited for).
    // SAFETY: the title passes one of our lists.
    let uploads = unsafe { &(*this.cast::<List>()).uploads };
    {
        let mut uploads = crate::lock_zoned!(uploads, "lock wait: list upload arena at reset");
        let _zone = larp_tracy::zone!("list: recycle upload arena at reset");
        uploads.clear_for_reuse();
    }
    // The parts of a recording that was cut and never submitted go with it
    // (a submission takes the parts it runs).
    let prepared = {
        // SAFETY: the title passes one of our lists, and neither records
        // into it nor submits it during its reset.
        let list = unsafe { &mut *this.cast_mut().cast::<List>() };
        {
            let _zone = larp_tracy::zone!("list: release unsubmitted parts at reset");
            list.earlier.clear();
        }
        let selection = if deferred() { None } else { crate::cardzones::recording_reset() };
        list.on_worker = deferred() || selection.is_some();
        static DIRECT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        list.direct_state = !list.on_worker && !cfg!(feature = "diagnostics")
            && *DIRECT.get_or_init(|| std::env::var_os("LARP_LIST_DIRECT_STATE").is_none_or(|v| v == "1"));
        (list.worker_scope, list.stream_chunk, list.recorder) = selection.unwrap_or((None, 0, crate::cardzones::Recorder::Shared));
        *list.first_indirect.get_mut() = list.recorder == crate::cardzones::Recorder::Surf;
        list.draft_size = draft_size(list.recorder, list.stream_chunk);
        list.gate.clear();
        list.taken.store(false, std::sync::atomic::Ordering::Relaxed);
        list.worked.store(false, std::sync::atomic::Ordering::Relaxed);
        list.syncs.store(0, std::sync::atomic::Ordering::Relaxed);
        !list.on_worker && list.host.as_deref_mut().is_some_and(crate::host::HostList::try_preopened_reset)
    };
    hold(this, pipeline);
    record_step(this, move |_, host, state| {
        {
            let _zone = larp_tracy::zone!("list: clear descriptor memo");
            crate::descriptor::host::clear_list_memo(std::ptr::from_ref(host) as usize);
        }
        if prepared {
            let _zone = larp_tracy::zone!("allocator: prepared title list");
        } else {
            let _zone = larp_tracy::zone!("list: reset host list");
            host.reset();
        }
        {
            let _zone = larp_tracy::zone!("list: record first profiling timestamp");
            crate::cardzones::own(host, crate::cardzones::START);
        }
        {
            let _zone = larp_tracy::zone!("list: reset draw state");
            state.reset(pipeline);
        }
    });
    S_OK
}

/// A resource barrier as titles pass it: type, flags, then a resource and
/// either a subresource and two states (transition) or a second resource
/// (aliasing). The same layout as the host's.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Barrier {
    kind: u32,
    flags: u32,
    first: This,
    second: u64,
    last: u64,
}

/// The barrier on host resources, or `None` if it names a resource the host
/// GPU does not have (buffers so far), or is a transition of a texture:
/// recorded here as the texture barrier it stands for
/// (`crate::barriers::title_transition`).
fn host_barrier(list: &crate::host::HostList, b: &Barrier) -> Option<Barrier> {
    use windows::core::Interface;
    // A title texture's host texture is named by enhanced barriers alone
    // (`crate::barriers`): a legacy barrier that names one names no
    // resource on the host, which is every resource. A texture of the
    // layer's own (an object at a loaded handle) is named as it is.
    let host = |r: This| -> Option<This> {
        let (copy, _) = crate::resource::host_side(r)?;
        Some(if copy.rest().is_some() { copy.texture.as_raw().cast_const().cast() } else { std::ptr::null() })
    };
    match b.kind {
        0 => {
            // A split barrier's first half: its second half transitions.
            const BEGIN_ONLY: u32 = 1;
            if b.flags & BEGIN_ONLY != 0 {
                return None;
            }
            if crate::resource::host_side(b.first).is_some() {
                let (subresource, before) = (b.second as u32, (b.second >> 32) as u32);
                crate::barriers::title_transition(list, b.first as usize, subresource, before, b.last as u32);
            }
            None
        }
        1 => Some(Barrier {
            first: if b.first.is_null() {
                b.first
            } else {
                host(b.first)?
            },
            second: if b.second == 0 {
                0
            } else {
                host(b.second as This)? as u64
            },
            ..*b
        }),
        2 => Some(Barrier {
            first: if b.first.is_null() {
                b.first
            } else {
                // A depth texture's unordered access is its colour twin's
                // (the host gives the depth texture none): the barrier is
                // on the texture shaders write, one of the layer's own.
                match crate::resource::twin_resource(b.first) {
                    Some(twin) => twin.as_raw().cast_const().cast(),
                    None => host(b.first)?,
                }
            },
            ..*b
        }),
        _ => None,
    }
}

/// An unordered access barrier on every resource: earlier shader writes
/// finish before later work reads or writes.
const UAV_BARRIER: Barrier = Barrier {
    kind: 2,
    flags: 0,
    first: std::ptr::null(),
    second: 0,
    last: 0,
};

/// In-place deduplication of legacy `ResourceBarrier` entries within a single
/// `ID3D12GraphicsCommandList::ResourceBarrier` call (`7fab98e`):
/// - If any global UAV barrier (`kind == 2, first == null`) is present, keeps
///   exactly one global UAV barrier and drops all other UAV barriers.
/// - Otherwise deduplicates identical per-resource UAV barriers.
/// - If any wildcard aliasing barrier (`kind == 1, first == null, second == 0`)
///   is present, keeps exactly one; otherwise deduplicates identical aliasing pairs.
/// - Preserves every transition (`kind == 0`) untouched.
fn dedup_host_barriers(barriers: &mut [Barrier]) -> usize {
    if barriers.len() <= 1 {
        return barriers.len();
    }
    let mut has_global_uav = false;
    let mut has_wildcard_alias = false;
    for b in barriers.iter() {
        if b.kind == 2 && b.first.is_null() {
            has_global_uav = true;
        } else if b.kind == 1 && b.first.is_null() && b.second == 0 {
            has_wildcard_alias = true;
        }
    }
    let mut kept_global_uav = false;
    let mut kept_wildcard_alias = false;
    let mut write = 0usize;
    for read in 0..barriers.len() {
        let b = barriers[read];
        match b.kind {
            2 => {
                if has_global_uav {
                    if !b.first.is_null() || kept_global_uav {
                        continue;
                    }
                    kept_global_uav = true;
                } else if barriers[..write]
                    .iter()
                    .any(|p| p.kind == 2 && p.first == b.first && p.flags == b.flags)
                {
                    continue;
                }
            }
            1 => {
                if has_wildcard_alias {
                    if !(b.first.is_null() && b.second == 0) || kept_wildcard_alias {
                        continue;
                    }
                    kept_wildcard_alias = true;
                } else if barriers[..write]
                    .iter()
                    .any(|p| p.kind == 1 && p.first == b.first && p.second == b.second && p.flags == b.flags)
                {
                    continue;
                }
            }
            _ => {}
        }
        barriers[write] = b;
        write += 1;
    }
    write
}

/// Returns the console's barrier "actions" (none).
extern "system" fn barrier(this: This, count: u32, barriers: *const Barrier) -> u32 {
    let _zone = larp_tracy::zone_fine!("list: barrier");
    if barriers.is_null() || count == 0 {
        return 0;
    }
    // SAFETY: the title passes `count` barriers.
    let barriers = unsafe { std::slice::from_raw_parts(barriers, count as usize) }.to_vec();
    if on_worker(this) {
        for b in &barriers {
            hold(this, b.first);
            if b.kind == 1 {
                hold(this, b.second as This);
            }
        }
    }
    record(this, move |_, list, _| host_barriers(list, &barriers));
    0
}

fn host_barriers(list: &crate::host::HostList, barriers: &[Barrier]) {
    {
        list.note_bind_change();
        let mut host: Vec<Barrier> = barriers
            .iter()
            .filter_map(|b| host_barrier(list, b))
            .collect();
        // Buffers have host copies, not resources the barrier can name:
        // a barrier on one waits for every shader write before it.
        if barriers.iter().any(|b| {
            b.kind != 1 && !b.first.is_null() && crate::resource::buffer_bytes(b.first).is_some()
        }) {
            host.push(UAV_BARRIER);
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::WaitsForBuffers, 1);
        }
        if crate::barriers::barrier_snipe_opt_enabled() {
            let len = dedup_host_barriers(&mut host);
            host.truncate(len);
        }
        if !host.is_empty() {
            #[cfg(feature = "diagnostics")]
            crate::barriers::other_barrier(list);
            use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_BARRIER;
            const _: () = assert!(size_of::<Barrier>() == size_of::<D3D12_RESOURCE_BARRIER>());
            // SAFETY: the same layout; borrowed resource pointers, never
            // released through this slice.
            let host = unsafe {
                std::slice::from_raw_parts(
                    host.as_ptr().cast::<D3D12_RESOURCE_BARRIER>(),
                    host.len(),
                )
            };
            list.before_gpu_work();
            // SAFETY: an open list and live resources.
            unsafe { list.list.ResourceBarrier(host) };
        }
    }
}

/// A command of the title's about to be recorded into the list uses
/// title texture `resource` in a way that needs legacy state `state`
/// (`crate::host::HostList::uses`): nothing for a resource with no host
/// texture.
#[cfg_attr(feature = "diagnostics", track_caller)]
pub(crate) fn uses(list: &crate::host::HostList, resource: This, state: u32) {
    if let Some((copy, _)) = crate::resource::host_side(resource) {
        list.uses(resource, &copy, state);
    }
}

const COPY_DEST: u32 = 0x400;
const COPY_SOURCE: u32 = 0x800;

/// `len` bytes at `offset` of a title buffer, if they are inside it.
fn buffer_range(buffer: This, offset: u64, len: u64) -> Option<*mut u8> {
    let (data, size) = crate::resource::buffer_bytes(buffer)?;
    let end = offset.checked_add(len)?;
    if end > size {
        tracing::warn!(offset, len, size, "copies: a range reaches outside its buffer");
        return None;
    }
    // SAFETY: inside the buffer, checked above.
    Some(unsafe { data.add(offset as usize) })
}

/// A GPU copy of the title's, `len` bytes from title address `src` to
/// `dst`, of which a side is memory the GPU owns
/// (`crate::regions::owned`), or whose source lies in a buffer object of
/// `crate::bufobj`'s class: recorded where the list stands, on the card,
/// from the source's host copy into the destination's. A side the GPU does
/// not own is handled as a shader's read or write of its copy: the source
/// brought up to date from title memory before the lists, the destination
/// declared written and put back into title memory after the submission. A
/// buffer object's copy holds the object's bytes as they were at the
/// recording (its first use uploads them; `tex_cmd_copy`'s staging buffer
/// is released right after the copy is recorded). False otherwise: the copy
/// is done in title memory at submission, as before.
fn copy_owned(list: &crate::host::HostList, dst: u64, src: u64, len: u64) -> bool {
    match resolve_copy(dst, src, len) {
        CopySource::Title => false,
        CopySource::Refused => true,
        CopySource::Card(copy) => {
            copy.record(list);
            true
        }
    }
}

enum CopySource {
    Title,
    Refused,
    Card(CardCopy),
}

struct CardCopy {
    from: std::sync::Arc<crate::shadow::Shadow>,
    to: std::sync::Arc<crate::shadow::Shadow>,
    host: &'static crate::host::Host,
    dst: u64,
    src: u64,
    len: u64,
    #[cfg(feature = "diagnostics")]
    owned_side: bool,
}

/// Resolve the title addresses at the call. A staging allocation may be
/// released or replaced as soon as the call returns.
fn resolve_copy(dst: u64, src: u64, len: u64) -> CopySource {
    let n = len as usize;
    // A buffer object of the class as the destination leaves it first: the
    // copy then finds its mirrored copy.
    crate::bufobj::destination(dst as usize, n);
    // The fed heap (`crate::heapfeed`) as either side: its card buffer holds
    // what the card wrote there, and a copy into it made in title memory
    // would not reach it.
    // A piece (`crate::pieces`) as either side: its bytes are on the card
    // only.
    let owned_side = crate::regions::owned(dst as usize, n)
        || crate::regions::owned(src as usize, n)
        || crate::heapfeed::holds(dst, len)
        || crate::heapfeed::holds(src, len)
        || crate::pieces::holds(dst, len)
        || crate::pieces::holds(src, len);
    if len == 0 || !(owned_side || crate::bufobj::in_one(src as usize, n)) {
        // Partly over a taken buffer (`crate::wcheap`): made in title
        // memory, whose bytes there are not the GPU's (counted).
        if len > 0 && (crate::regions::touches_taken(dst as usize, n) || crate::regions::touches_taken(src as usize, n)) {
            crate::regions::refused(crate::regions::Refused::CopyPart, dst as usize, n);
        }
        return CopySource::Title;
    }
    let (Some(from), Some(to), Some(host)) =
        (crate::shadow::find(src, len), crate::shadow::find(dst, len), crate::host::host())
    else {
        // Only a buffer object's source: done in title memory, which holds
        // its bytes.
        if !owned_side {
            return CopySource::Title;
        }
        crate::regions::refused(crate::regions::Refused::Copy, dst as usize, n);
        return CopySource::Refused;
    };
    if from.left(src) < len || to.left(dst) < len {
        if !owned_side {
            return CopySource::Title;
        }
        crate::regions::refused(crate::regions::Refused::Copy, dst as usize, n);
        return CopySource::Refused;
    }
    CopySource::Card(CardCopy {
        from, to, host, dst, src, len,
        #[cfg(feature = "diagnostics")]
        owned_side,
    })
}

impl CardCopy {
    // Pieces have a separate dirty index. Uploaded buffers have title-side
    // lock tracking. Both must be observed by the calling thread.
    fn may_queue(&self) -> bool {
        !self.from.uploaded() && !self.to.uploaded()
            && !self.from.pieces_buffer() && !self.to.pieces_buffer()
    }

    fn record(self, list: &crate::host::HostList) {
        let Self {
            from, to, host, dst, src, len,
            #[cfg(feature = "diagnostics")]
            owned_side,
        } = self;
        let n = len as usize;
        from.refresh(list, src, len, crate::askwhy::Ask::sized(crate::askwhy::Who::CopySource, len));
        to.refresh(list, dst, len, crate::askwhy::Ask::sized(crate::askwhy::Who::CopyDest, len));
        to.gpu_writes(list, dst, len);
        let (at, into) = (from.offset(src), to.offset(dst));
        #[cfg(feature = "diagnostics")]
        if owned_side {
            crate::regions::on_card(dst as usize, src as usize, n);
            list.note_op(|| format!("title copy {src:#x} -> {dst:#x} ({len:#x} bytes) on the card, memory the GPU owns"));
        } else {
            list.note_op(|| format!("title copy {src:#x} -> {dst:#x} ({len:#x} bytes) on the card, from a buffer object's copy"));
        }
        crate::barriers::wait(list, crate::barriers::Wait::BufferCopyBefore);
        // SAFETY: an open list; the ranges lie in the live buffers (checked
        // above), which the list keeps.
        unsafe {
            if std::sync::Arc::ptr_eq(&from, &to) {
                // One buffer: through one of the list's own.
                use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE};
                let Some(through) = (if crate::heaps::uav_pool_opt_enabled() {
                    // `CopyBufferRegion` immediately overwrites `[0..len)` before reading it back.
                    host.uav_buffer_scratch(crate::hostmem::Pool::Bind, len)
                } else {
                    host.uav_buffer(crate::hostmem::Pool::Bind, len)
                }) else {
                    crate::regions::refused(crate::regions::Refused::Copy, dst as usize, n);
                    return;
                };
                list.before_gpu_work();
                list.list.CopyBufferRegion(&through, 0, &from.buffer, at, len);
                list.list.ResourceBarrier(&[crate::host::transition(
                    &through,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
                crate::barriers::wait(list, crate::barriers::Wait::CopyBetween);
                list.before_gpu_work();
                list.list.CopyBufferRegion(&to.buffer, into, &through, 0, len);
                list.keep(&through);
            } else {
                list.before_gpu_work();
                list.list.CopyBufferRegion(&to.buffer, into, &from.buffer, at, len);
            }
        }
        crate::barriers::wait(list, crate::barriers::Wait::BufferCopyAfter);
    }
}

/// Buffer to buffer: both are host memory, copied at submission (on the
/// card where a side is memory the GPU owns, [`copy_owned`]).
extern "system" fn copy_buffer_region(
    this: This,
    dst: This,
    dst_offset: u64,
    src: This,
    src_offset: u64,
    len: u64,
) {
    let _zone = larp_tracy::zone_fine!("list: copy buffer region");
    // Eight-byte copies may consume the pending ray tracing size table.
    // Its slot must be read synchronously in the original command order.
    if len != 8 && worker_batches(this)
        && let Some(dst_at) = buffer_range(dst, dst_offset, len)
        && let Some(src_at) = buffer_range(src, src_offset, len)
    {
        let (to, from) = (dst_at as u64, src_at as u64);
        let copy = resolve_copy(to, from, len);
        if matches!(&copy, CopySource::Card(c) if !c.may_queue()) {
            if let Some(list) = host_list(this) {
                list.note_bind_change();
                if let CopySource::Card(c) = copy {
                    c.record(list);
                }
            }
        } else {
            hold(this, dst);
            hold(this, src);
            record_step(this, move |_, list, _| {
                list.note_bind_change();
                match copy {
                    CopySource::Card(c) => c.record(list),
                    CopySource::Title => list.defer_copy(to as *mut u8, from as *mut u8, len as usize, crate::host::StepFrom::CopyRegion),
                    CopySource::Refused => {}
                }
            });
        }
        return;
    }
    if let Some(list) = host_list(this) {
        list.note_bind_change();
        if let Some(to) = buffer_range(dst, dst_offset, len)
            && let Some(from) = buffer_range(src, src_offset, len)
            && !crate::rt::size_copied(list, to as usize, from as usize, len)
            && !copy_owned(list, to as u64, from as u64, len)
        {
            list.defer_copy(to, from, len as usize, crate::host::StepFrom::CopyRegion);
        }
    }
}

/// Whether one of two resources is a target in a stand-in format and the
/// other is not ([`crate::resource::target_format`]): their texels differ
/// in size, so the host cannot copy between them (logged once).
fn unlike(dst: This, src: This) -> bool {
    let unlike = crate::resource::stands_in(dst) != crate::resource::stands_in(src);
    if unlike {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            tracing::warn!(?dst, ?src, "copies: a copy between a stand-in target and title-format texels skipped (said once)")
        });
    }
    unlike
}

extern "system" fn copy_resource(this: This, dst: This, src: This) {
    let _zone = larp_tracy::zone_fine!("list: copy resource");
    let Some(list) = host_list(this) else {
        return;
    };
    list.note_bind_change();
    if let (Some(to), Some(from)) = (
        crate::resource::host_resource(dst),
        crate::resource::host_resource(src),
    ) {
        if unlike(dst, src) {
            return;
        }
        // A source the title fills holds what its statements put there
        // (diagnostics: a use before any, counted).
        #[cfg(feature = "diagnostics")]
        if crate::texture::title_written(from) {
            crate::texture::used(src);
        }
        uses(list, dst, COPY_DEST);
        uses(list, src, COPY_SOURCE);
        crate::texture::host_written(dst);
        #[cfg(feature = "diagnostics")]
        list.note_op(|| format!("copy resource {src:?} to {dst:?}"));
        list.before_gpu_work();
        // SAFETY: an open list and live textures.
        unsafe { list.list.CopyResource(to, from) };
    } else if let (Some((to, a)), Some((from, b))) = (
        crate::resource::buffer_bytes(dst),
        crate::resource::buffer_bytes(src),
    ) && !copy_owned(list, to as u64, from as u64, a.min(b))
    {
        list.defer_copy(to, from, a.min(b) as usize, crate::host::StepFrom::CopyResource);
    }
}

extern "system" fn copy_resource_x(this: This, dst: This, src: This, _flags: u32) {
    copy_resource(this, dst, src);
}

/// A copy location as titles pass it, laid out as the host's: a resource,
/// then a subresource index (type 0) or a placed footprint (type 1).
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CopyLocation {
    resource: This,
    kind: u32,
    footprint: crate::resource::PlacedFootprint,
}

/// Texture to texture on the GPU; buffer to texture through an upload
/// buffer filled at submission. Texture to buffer (read back) is not done
/// yet.
extern "system" fn copy_texture_region(
    this: This,
    dst: *const CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: *const CopyLocation,
    source_box: *const [u32; 6],
) {
    let _zone = larp_tracy::zone_fine!("list: copy texture region");
    use windows::Win32::Graphics::Direct3D12::{D3D12_BOX, D3D12_TEXTURE_COPY_LOCATION};
    use windows::core::Interface;
    const FOOTPRINT: u32 = 1;
    // SAFETY: the title passes both locations (null is tolerated).
    let (Some(list), Some(&dst), Some(&src)) = (host_list(this), unsafe { dst.as_ref() }, unsafe {
        src.as_ref()
    }) else {
        return;
    };
    list.note_bind_change();
    let Some(to) = crate::resource::host_resource(dst.resource) else {
        // Texture to buffer: a read back. The list copies the texels
        // into a host buffer of ours; once it has run they go to the
        // title's buffer (`HostList::defer_read_back`).
        // The title reads two tiny float targets back every frame (5x1
        // and 1x1 RGBA32F, 80 and 16 bytes: one run), and read a buffer
        // nobody wrote.
        static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let made = read_back(list, dst, x, y, z, src, source_box);
        if n <= 16 || n.is_multiple_of(4096) || made.is_err() {
            static REFUSED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            if made.is_err() && REFUSED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 16 {
                return;
            }
            let source = crate::resource::host_resource(src.resource).map(|r| {
                // SAFETY: a live resource.
                let d = unsafe { r.GetDesc() };
                format!("{}x{} f{} mips {}", d.Width, d.Height, d.Format.0, d.MipLevels)
            });
            tracing::debug!(
                copies = n,
                made = ?made,
                source = ?source,
                source_kind = src.kind,
                destination_kind = dst.kind,
                destination_offset = dst.footprint.offset,
                destination_bytes = ?dst.footprint.bytes(),
                "copies: a texture to buffer copy (a read back)"
            );
        }
        return;
    };
    if unlike(dst.resource, src.resource) {
        return;
    }
    let mut from = src;
    let _upload; // keeps the source alive while this call records it
    #[cfg(feature = "diagnostics")]
    let mut read = None;
    if src.kind == FOOTPRINT {
        let (Some(host), Some(bytes)) = (crate::host::host(), src.footprint.bytes()) else {
            return;
        };
        let Some(data) = buffer_range(src.resource, src.footprint.offset, bytes) else {
            return;
        };
        // Memory the GPU owns: from its host copy, on the card.
        let (buffer, offset) = if crate::regions::owned(data as usize, bytes as usize) {
            let Some(placed) = owned_footprint_source(list, host, data as u64, bytes) else {
                return;
            };
            placed
        } else {
            let Some((buffer, staging)) = list.upload(host, bytes) else {
                return;
            };
            // The list owns this mapped D3D12 upload buffer. Wine can report
            // its address as MEM_FREE, so use the host-upload path.
            list.defer_fill(staging, data, bytes as usize, crate::host::StepFrom::FillFootprint);
            (buffer, 0)
        };
        from.resource = buffer.as_raw().cast_const().cast();
        from.footprint.offset = offset;
        #[cfg(feature = "diagnostics")]
        {
            // SAFETY: a live buffer.
            read = Some((unsafe { buffer.GetGPUVirtualAddress() } + offset, bytes));
        }
        _upload = buffer;
    } else {
        let Some(texture) = crate::resource::host_resource(src.resource) else {
            return;
        };
        #[cfg(feature = "diagnostics")]
        if crate::texture::title_written(texture) {
            crate::texture::used(src.resource);
        }
        uses(list, src.resource, COPY_SOURCE);
        from.resource = texture.as_raw().cast_const().cast();
    }
    uses(list, dst.resource, COPY_DEST);
    crate::texture::host_written(dst.resource);
    let mut to_location = dst;
    to_location.resource = to.as_raw().cast_const().cast();
    let host_box = (!source_box.is_null()).then(|| source_box.cast::<D3D12_BOX>());
    #[cfg(feature = "diagnostics")]
    {
        let text = || {
            // SAFETY: a live texture; the box is the title's or null.
            let (d, b) = unsafe { (to.GetDesc(), host_box.map(|b| *b)) };
            format!(
                "copy to {:?} {}x{} f{} sub/kind {} at {x},{y},{z} from {:?} kind {} footprint {:?} box {b:?}",
                dst.resource,
                d.Width,
                d.Height,
                d.Format.0,
                dst.kind,
                src.resource,
                src.kind,
                (src.kind == FOOTPRINT).then_some(src.footprint)
            )
        };
        match read {
            Some(range) => list.note_read(text, range),
            None => list.note_op(text),
        }
    }
    const _: () = assert!(size_of::<CopyLocation>() == size_of::<D3D12_TEXTURE_COPY_LOCATION>());
    list.before_gpu_work();
    // SAFETY: an open list; both locations in the host's layout, naming
    // live resources; the box is the title's (same layout).
    unsafe {
        list.list.CopyTextureRegion(
            (&raw const to_location).cast(),
            x,
            y,
            z,
            (&raw const from).cast(),
            host_box,
        )
    };
}

/// The buffer and offset a buffer-to-texture copy reads `bytes` of title
/// memory at `data` from, memory the GPU owns: its host copy, where the
/// offset suits a placed footprint (512 bytes); else a buffer of the list's
/// own the bytes are first copied into on the card. `None` (said once) if
/// there is no host copy.
fn owned_footprint_source(
    list: &crate::host::HostList,
    host: &crate::host::Host,
    data: u64,
    bytes: u64,
) -> Option<(windows::Win32::Graphics::Direct3D12::ID3D12Resource, u64)> {
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT,
    };
    let Some(shadow) = crate::shadow::find(data, bytes).filter(|s| s.left(data) >= bytes) else {
        crate::regions::refused(crate::regions::Refused::Copy, data as usize, bytes as usize);
        return None;
    };
    shadow.refresh(list, data, bytes, crate::askwhy::Ask::sized(crate::askwhy::Who::CopySource, bytes));
    #[cfg(feature = "diagnostics")]
    crate::regions::on_card(0, data as usize, bytes as usize);
    let at = shadow.offset(data);
    crate::barriers::wait(list, crate::barriers::Wait::CopyBefore);
    if at.is_multiple_of(u64::from(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT)) {
        return Some((shadow.buffer.clone(), at));
    }
    let Some(through) = (if crate::heaps::uav_pool_opt_enabled() {
        // `CopyBufferRegion` immediately overwrites `[0..bytes)` before `CopyTextureRegion` reads it.
        host.uav_buffer_scratch(crate::hostmem::Pool::Bind, bytes)
    } else {
        host.uav_buffer(crate::hostmem::Pool::Bind, bytes)
    }) else {
        crate::regions::refused(crate::regions::Refused::Copy, data as usize, bytes as usize);
        return None;
    };
    list.before_gpu_work();
    // SAFETY: an open list; the range lies in the live copy (checked
    // above); `through` is fresh, so in the common state until this copy.
    unsafe {
        list.list.CopyBufferRegion(&through, 0, &shadow.buffer, at, bytes);
        list.list.ResourceBarrier(&[crate::host::transition(
            &through,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        )]);
    }
    list.keep(&through);
    Some((through, 0))
}

/// Records a texture to buffer copy (a read back) of [`copy_texture_region`]
/// into `list`, or says why not.
#[allow(clippy::too_many_arguments)] // the method's own arguments
fn read_back(
    list: &crate::host::HostList,
    dst: CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: CopyLocation,
    source_box: *const [u32; 6],
) -> Result<(), &'static str> {
    use windows::Win32::Graphics::Direct3D12::D3D12_BOX;
    use windows::core::Interface;
    const FOOTPRINT: u32 = 1;
    if dst.kind != FOOTPRINT || src.kind == FOOTPRINT {
        return Err("not a texture subresource into a placed footprint");
    }
    if (x, y, z) != (0, 0, 0) {
        return Err("a destination corner other than the footprint's");
    }
    let host = crate::host::host().ok_or("no host")?;
    let (footprint, [size, row, rows, pitch]) = dst.footprint.host_rows().ok_or("an unknown format")?;
    // The title's buffer holds every row at its own pitch.
    let bytes = pitch * (rows - 1) + row;
    let data = buffer_range(dst.resource, dst.footprint.offset, bytes).ok_or("a destination outside its buffer")?;
    // A buffer object of `crate::bufobj`'s class there leaves it: the texels
    // go to title memory.
    crate::bufobj::destination(data as usize, bytes as usize);
    let texture = crate::resource::host_resource(src.resource).ok_or("no host texture")?;
    // Memory the GPU owns: straight into its host copy, on the card, where
    // the title's rows are pitched as the host's and the offset suits a
    // placed footprint; else not made (said once).
    let owned = if crate::regions::owned(data as usize, bytes as usize) {
        use windows::Win32::Graphics::Direct3D12::D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT;
        let mut title = dst.footprint;
        title.offset = 0;
        let copy = crate::shadow::find(data as u64, bytes).filter(|s| s.left(data as u64) >= bytes);
        let Some(copy) = copy.filter(|c| {
            title == footprint && c.offset(data as u64).is_multiple_of(u64::from(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT))
        }) else {
            crate::regions::refused(crate::regions::Refused::ReadBack, data as usize, bytes as usize);
            return Err("into memory the GPU owns, with rows or an offset the host cannot copy to");
        };
        copy.refresh(list, data as u64, bytes, crate::askwhy::Ask::sized(crate::askwhy::Who::CopyDest, bytes as u64));
        copy.gpu_writes(list, data as u64, bytes);
        #[cfg(feature = "diagnostics")]
        crate::regions::on_card(data as usize, 0, bytes as usize);
        title.offset = copy.offset(data as u64);
        Some((copy.buffer.clone(), title))
    } else {
        None
    };
    if let Some((buffer, placed)) = owned {
        #[cfg(feature = "diagnostics")]
        if crate::texture::title_written(texture) {
            crate::texture::used(src.resource);
        }
        uses(list, src.resource, COPY_SOURCE);
        let mut from = src;
        from.resource = texture.as_raw().cast_const().cast();
        let mut to = dst;
        to.resource = buffer.as_raw().cast_const().cast();
        to.footprint = placed;
        let host_box = (!source_box.is_null()).then(|| source_box.cast::<D3D12_BOX>());
        crate::barriers::wait(list, crate::barriers::Wait::CopyBefore);
        list.before_gpu_work();
        // SAFETY: an open list; both locations in the host's layout, naming
        // a live texture and the live host copy, which the list keeps; the
        // footprint lies in the copy (checked above); the box is the
        // title's.
        unsafe {
            list.list
                .CopyTextureRegion((&raw const to).cast(), 0, 0, 0, (&raw const from).cast(), host_box)
        };
        crate::barriers::wait(list, crate::barriers::Wait::CopyAfter);
        return Ok(());
    }
    let buffer = host.read_back_buffer(crate::hostmem::Pool::ReadBack, size).ok_or("no read-back buffer")?;
    #[cfg(feature = "diagnostics")]
    if crate::texture::title_written(texture) {
        crate::texture::used(src.resource);
    }
    uses(list, src.resource, COPY_SOURCE);
    let mut from = src;
    from.resource = texture.as_raw().cast_const().cast();
    let mut to = dst;
    to.resource = buffer.as_raw().cast_const().cast();
    to.footprint = footprint;
    let host_box = (!source_box.is_null()).then(|| source_box.cast::<D3D12_BOX>());
    #[cfg(feature = "diagnostics")]
    list.note_op(|| {
        format!(
            "read back of {:?} sub {} into buffer {:?}+{:#x}: {rows} rows of {row} bytes",
            src.resource, src.footprint.offset as u32, dst.resource, dst.footprint.offset
        )
    });
    list.before_gpu_work();
    // SAFETY: an open list; both locations in the host's layout (asserted
    // in `copy_texture_region`), naming a live texture and our buffer, which
    // the list keeps until it is reset; the box is the title's.
    unsafe {
        list.list
            .CopyTextureRegion((&raw const to).cast(), 0, 0, 0, (&raw const from).cast(), host_box)
    };
    list.defer_read_back(buffer, data, [row as usize, rows as usize, pitch as usize]);
    Ok(())
}

/// The title's copy of a readback item's level, where it states it
/// (`gctx_copy_from_texture_memory_q`, `crate::copyback::buffers`
/// `item_copy`): subresource `subresource` of title texture `resource` into
/// the item's block `buffer` at `footprint`, recorded in title list `this`
/// where it stands, as a read back of [`copy_texture_region`]'s.
/// False if there is no list or host copy.
pub(crate) fn copy_into_block(
    this: This,
    resource: This,
    subresource: u32,
    buffer: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    footprint: windows::Win32::Graphics::Direct3D12::D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
) -> bool {
    use windows::Win32::Graphics::Direct3D12::*;
    let (Some(list), Some(copy)) = (host_list(this), crate::resource::host_copy(resource)) else {
        return false;
    };
    let texture = &copy.texture;
    // Bracket title-managed textures with a COPY_SOURCE layout barrier when
    // their current layout does not allow copy reads (fixes black in-game
    // phone photos; `larp-amd` #393 / `8116a80f`).
    let bracket = if copy.rest().is_none() {
        list.layout_now(&copy)
            .filter(|&l| !crate::barriers::holds(l, crate::barriers::ACCESS_COPY_SOURCE))
            .map(|l| crate::barriers::around(texture, [subresource, 0, 0, 0, 0, 0], l, crate::barriers::ACCESS_COPY_SOURCE))
    } else {
        None
    };
    #[cfg(feature = "diagnostics")]
    if crate::texture::title_written(texture) {
        crate::texture::used(resource);
    }
    uses(list, resource, COPY_SOURCE);
    #[cfg(feature = "diagnostics")]
    list.note_op(|| format!("copy of {resource:?} sub {subresource} into a readback item's block"));
    if let Some([to_barrier, _]) = bracket {
        crate::barriers::record_textures(&list.list, &[to_barrier]);
    } else if copy.rest().is_none() {
        crate::barriers::wait(list, crate::barriers::Wait::CopyBefore);
    }
    // SAFETY: an open list; a live texture and our buffer, which the list
    // keeps until it is reset; the footprint lies in the buffer.
    unsafe {
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(buffer),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: subresource },
        };
        list.before_gpu_work();
        list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
    }
    if let Some([_, from_barrier]) = bracket {
        crate::barriers::record_textures(&list.list, &[from_barrier]);
    }
    list.keep(buffer);
    true
}

#[allow(clippy::too_many_arguments)] // the method's own arguments
extern "system" fn copy_texture_region_x(
    this: This,
    dst: *const CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: *const CopyLocation,
    source_box: *const [u32; 6],
    _flags: u32,
) {
    copy_texture_region(this, dst, x, y, z, src, source_box);
}

extern "system" fn resolve(
    this: This,
    dst: This,
    dst_sub: u32,
    src: This,
    src_sub: u32,
    format: u32,
) {
    let _zone = larp_tracy::zone_fine!("list: resolve");
    if let Some(list) = host_list(this)
        && let (Some(to), Some(from)) = (
            crate::resource::host_resource(dst),
            crate::resource::host_resource(src),
        )
    {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Direct3D12::{
            D3D12_RESOLVE_MODE_AVERAGE, ID3D12GraphicsCommandList1,
        };
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
        use windows::core::Interface;
        const RESOLVE_DEST: u32 = 0x1000;
        const RESOLVE_SOURCE: u32 = 0x2000;
        if unlike(dst, src) {
            return;
        }
        uses(list, dst, RESOLVE_DEST);
        uses(list, src, RESOLVE_SOURCE);
        crate::texture::host_written(dst);
        #[cfg(feature = "diagnostics")]
        list.note_op(|| format!("resolve {src:?} to {dst:?} format {format}"));
        list.before_gpu_work();
        // SAFETY: an open list and live textures; the region is inside both.
        unsafe {
            let (a, b) = (to.GetDesc(), from.GetDesc());
            let format = if crate::resource::stands_in(dst) { a.Format } else { DXGI_FORMAT(format as i32) };
            if (a.Width, a.Height) == (b.Width, b.Height) {
                list.list
                    .ResolveSubresource(to, dst_sub, from, src_sub, format);
            } else if let Ok(list1) = list.list.cast::<ID3D12GraphicsCommandList1>() {
                // The console clips a larger source to the destination.
                let rect = RECT {
                    left: 0,
                    top: 0,
                    right: a.Width.min(b.Width) as i32,
                    bottom: a.Height.min(b.Height) as i32,
                };
                list1.ResolveSubresourceRegion(
                    to,
                    dst_sub,
                    0,
                    0,
                    from,
                    src_sub,
                    Some(&rect),
                    format,
                    D3D12_RESOLVE_MODE_AVERAGE,
                );
            }
        }
    }
}

#[repr(C)]
pub(crate) struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// Canonicalizes `-0.0f` to `+0.0f` for fast-clear / Hi-Z matching without
/// altering any non-zero or NaN bit pattern.
#[inline(always)]
fn canonicalize_clear_f32(v: f32) -> f32 {
    if v == 0.0 { 0.0 } else { v }
}

fn format_has_stencil(format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT) -> bool {
    use windows::Win32::Graphics::Dxgi::Common::*;
    matches!(
        format,
        DXGI_FORMAT_D24_UNORM_S8_UINT
            | DXGI_FORMAT_R24G8_TYPELESS
            | DXGI_FORMAT_R24_UNORM_X8_TYPELESS
            | DXGI_FORMAT_X24_TYPELESS_G8_UINT
            | DXGI_FORMAT_D32_FLOAT_S8X24_UINT
            | DXGI_FORMAT_R32G8X24_TYPELESS
            | DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS
            | DXGI_FORMAT_X32_TYPELESS_G8X24_UINT
    )
}

fn format_plane_count(format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT) -> u32 {
    use windows::Win32::Graphics::Dxgi::Common::*;
    if format_has_stencil(format)
        || matches!(
            format,
            DXGI_FORMAT_NV12
                | DXGI_FORMAT_P010
                | DXGI_FORMAT_P016
                | DXGI_FORMAT_420_OPAQUE
                | DXGI_FORMAT_NV11
        )
    {
        2
    } else {
        1
    }
}

fn rtv_discard_range(
    res: &windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC,
    view: Option<&windows::Win32::Graphics::Direct3D12::D3D12_RENDER_TARGET_VIEW_DESC>,
    has_rects: bool,
) -> Option<(u32, u32)> {
    use windows::Win32::Graphics::Direct3D12::*;
    if has_rects {
        return None;
    }
    if res.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER
        || res.Dimension == D3D12_RESOURCE_DIMENSION_UNKNOWN
        || (res.Flags & D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET).0 == 0
    {
        return None;
    }
    let mips = u32::from(res.MipLevels).max(1);
    if let Some(v) = view
        && v.ViewDimension == D3D12_RTV_DIMENSION_TEXTURE3D
    {
        // SAFETY: `v.ViewDimension == D3D12_RTV_DIMENSION_TEXTURE3D`.
        let t = unsafe { v.Anonymous.Texture3D };
        if t.MipSlice >= mips {
            return None;
        }
        let mip_depth = (u32::from(res.DepthOrArraySize) >> t.MipSlice).max(1);
        return if t.FirstWSlice == 0 && (t.WSize == u32::MAX || t.WSize >= mip_depth) {
            Some((t.MipSlice, 1))
        } else {
            None
        };
    }
    let array_size = if res.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D {
        1
    } else {
        u32::from(res.DepthOrArraySize).max(1)
    };
    let planes = format_plane_count(res.Format);
    let Some(v) = view else {
        return if mips == 1 {
            Some((0, array_size))
        } else if array_size == 1 {
            Some((0, 1))
        } else {
            None
        };
    };
    // SAFETY: each union arm is selected by `v.ViewDimension`.
    unsafe {
        match v.ViewDimension {
            D3D12_RTV_DIMENSION_TEXTURE1D => {
                let t = v.Anonymous.Texture1D;
                (t.MipSlice < mips).then_some((t.MipSlice, 1))
            }
            D3D12_RTV_DIMENSION_TEXTURE1DARRAY => {
                let t = v.Anonymous.Texture1DArray;
                if t.MipSlice >= mips || t.FirstArraySlice >= array_size {
                    return None;
                }
                let count = if t.ArraySize == u32::MAX { array_size - t.FirstArraySlice } else { t.ArraySize };
                if count == 0 || t.FirstArraySlice.checked_add(count)? > array_size {
                    return None;
                }
                if count == 1 {
                    Some((t.MipSlice + t.FirstArraySlice * mips, 1))
                } else if mips == 1 {
                    Some((t.FirstArraySlice, count))
                } else {
                    None
                }
            }
            D3D12_RTV_DIMENSION_TEXTURE2D => {
                let t = v.Anonymous.Texture2D;
                if t.MipSlice >= mips || t.PlaneSlice >= planes {
                    return None;
                }
                Some((t.MipSlice + t.PlaneSlice * mips * array_size, 1))
            }
            D3D12_RTV_DIMENSION_TEXTURE2DARRAY => {
                let t = v.Anonymous.Texture2DArray;
                if t.MipSlice >= mips || t.PlaneSlice >= planes || t.FirstArraySlice >= array_size {
                    return None;
                }
                let count = if t.ArraySize == u32::MAX { array_size - t.FirstArraySlice } else { t.ArraySize };
                if count == 0 || t.FirstArraySlice.checked_add(count)? > array_size {
                    return None;
                }
                let plane_base = t.PlaneSlice * mips * array_size;
                if count == 1 {
                    Some((plane_base + t.MipSlice + t.FirstArraySlice * mips, 1))
                } else if mips == 1 {
                    Some((plane_base + t.FirstArraySlice, count))
                } else {
                    None
                }
            }
            D3D12_RTV_DIMENSION_TEXTURE2DMS => Some((0, 1)),
            D3D12_RTV_DIMENSION_TEXTURE2DMSARRAY => {
                let t = v.Anonymous.Texture2DMSArray;
                if t.FirstArraySlice >= array_size {
                    return None;
                }
                let count = if t.ArraySize == u32::MAX { array_size - t.FirstArraySlice } else { t.ArraySize };
                if count == 0 || t.FirstArraySlice.checked_add(count)? > array_size {
                    return None;
                }
                Some((t.FirstArraySlice, count))
            }
            _ => None,
        }
    }
}

fn dsv_discard_ranges(
    res: &windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC,
    view: Option<&windows::Win32::Graphics::Direct3D12::D3D12_DEPTH_STENCIL_VIEW_DESC>,
    clear_flags: u32,
    has_rects: bool,
) -> [Option<(u32, u32)>; 2] {
    use windows::Win32::Graphics::Direct3D12::*;
    if has_rects
        || res.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER
        || res.Dimension == D3D12_RESOURCE_DIMENSION_UNKNOWN
        || (res.Flags & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL).0 == 0
    {
        return [None, None];
    }
    let mips = u32::from(res.MipLevels).max(1);
    let array_size = u32::from(res.DepthOrArraySize).max(1);
    let has_stencil = format_has_stencil(res.Format);
    let dsv_flags = view.map_or(0, |v| v.Flags.0);
    let discard_depth = (clear_flags & 1 != 0) && (dsv_flags & D3D12_DSV_FLAG_READ_ONLY_DEPTH.0 == 0);
    let discard_stencil =
        has_stencil && (clear_flags & 2 != 0) && (dsv_flags & D3D12_DSV_FLAG_READ_ONLY_STENCIL.0 == 0);
    if !discard_depth && !discard_stencil {
        return [None, None];
    }
    let plane0: Option<(u32, u32)> = match view {
        None => {
            if mips == 1 {
                Some((0, array_size))
            } else if array_size == 1 {
                Some((0, 1))
            } else {
                None
            }
        }
        Some(v) => unsafe {
            match v.ViewDimension {
                D3D12_DSV_DIMENSION_TEXTURE1D => {
                    let t = v.Anonymous.Texture1D;
                    (t.MipSlice < mips).then_some((t.MipSlice, 1))
                }
                D3D12_DSV_DIMENSION_TEXTURE1DARRAY => {
                    let t = v.Anonymous.Texture1DArray;
                    if t.MipSlice >= mips || t.FirstArraySlice >= array_size {
                        None
                    } else {
                        let count = if t.ArraySize == u32::MAX { array_size - t.FirstArraySlice } else { t.ArraySize };
                        if count == 0 || t.FirstArraySlice.checked_add(count).is_none_or(|e| e > array_size) {
                            None
                        } else if count == 1 {
                            Some((t.MipSlice + t.FirstArraySlice * mips, 1))
                        } else if mips == 1 {
                            Some((t.FirstArraySlice, count))
                        } else {
                            None
                        }
                    }
                }
                D3D12_DSV_DIMENSION_TEXTURE2D => {
                    let t = v.Anonymous.Texture2D;
                    (t.MipSlice < mips).then_some((t.MipSlice, 1))
                }
                D3D12_DSV_DIMENSION_TEXTURE2DARRAY => {
                    let t = v.Anonymous.Texture2DArray;
                    if t.MipSlice >= mips || t.FirstArraySlice >= array_size {
                        None
                    } else {
                        let count = if t.ArraySize == u32::MAX { array_size - t.FirstArraySlice } else { t.ArraySize };
                        if count == 0 || t.FirstArraySlice.checked_add(count).is_none_or(|e| e > array_size) {
                            None
                        } else if count == 1 {
                            Some((t.MipSlice + t.FirstArraySlice * mips, 1))
                        } else if mips == 1 {
                            Some((t.FirstArraySlice, count))
                        } else {
                            None
                        }
                    }
                }
                D3D12_DSV_DIMENSION_TEXTURE2DMS => Some((0, 1)),
                D3D12_DSV_DIMENSION_TEXTURE2DMSARRAY => {
                    let t = v.Anonymous.Texture2DMSArray;
                    if t.FirstArraySlice >= array_size {
                        None
                    } else {
                        let count = if t.ArraySize == u32::MAX { array_size - t.FirstArraySlice } else { t.ArraySize };
                        if count == 0 || t.FirstArraySlice.checked_add(count).is_none_or(|e| e > array_size) {
                            None
                        } else {
                            Some((t.FirstArraySlice, count))
                        }
                    }
                }
                _ => None,
            }
        },
    };
    let Some((first0, count)) = plane0 else {
        return [None, None];
    };
    let plane_stride = mips * array_size;
    match (discard_depth, discard_stencil) {
        (true, true) => {
            if first0 == 0 && count == plane_stride {
                [Some((0, 2 * plane_stride)), None]
            } else {
                [Some((first0, count)), Some((first0 + plane_stride, count))]
            }
        }
        (true, false) => [Some((first0, count)), None],
        (false, true) => [Some((first0 + plane_stride, count)), None],
        (false, false) => [None, None],
    }
}

extern "system" fn clear_rtv(
    this: This,
    handle: u64,
    color: *const [f32; 4],
    count: u32,
    rects: *const Rect,
) {
    let _zone = larp_tracy::zone_fine!("list: clear");
    // SAFETY: the title supplies count RECTs until this call returns.
    let rects: Option<&[windows::Win32::Foundation::RECT]> = (count > 0 && !rects.is_null()).then(|| {
        unsafe { std::slice::from_raw_parts(rects.cast(), count as usize) }
    });
    if worker_batches(this) && let Some(record) = crate::descriptor::rtv_record(handle) {
        // SAFETY: the title supplies the color and count rectangles for
        // the duration of the call. The next title write can reuse all three.
        let color = unsafe { color.as_ref() }.copied();
        let rects = rects.map(<[_]>::to_vec);
        hold(this, record.resource);
        record_step(this, move |_, list, _| clear_target(list, record, color.as_ref(), rects.as_deref()));
        return;
    }
    let (Some(list), Some(record)) = (host_list(this), crate::descriptor::rtv_record(handle))
    else {
        return;
    };
    // SAFETY: the title supplies four floats for the duration of the call.
    clear_target(list, record, unsafe { color.as_ref() }, rects);
}

fn clear_target(
    list: &crate::host::HostList,
    record: crate::descriptor::RtvRecord,
    color: Option<&[f32; 4]>,
    rects: Option<&[windows::Win32::Foundation::RECT]>,
) {
    list.note_bind_change();
    let (Some(texture), Some(host), Some(color)) = (
        crate::resource::host_resource(record.resource),
        crate::host::host(),
        color,
    ) else {
        return;
    };
    #[cfg(feature = "diagnostics")]
    let count = rects.map_or(0, <[_]>::len);
    #[cfg(feature = "diagnostics")]
    crate::capture::op(std::ptr::from_ref(list) as usize, || {
        // SAFETY: a live resource.
        let d = unsafe { texture.GetDesc() };
        format!(
            "clear colour of {:#x} {}x{} f{} to {color:?}, {count} rectangles",
            record.resource as usize, d.Width, d.Height, d.Format.0
        )
    });
    #[cfg(feature = "diagnostics")]
    crate::passrec::clear(list, record.resource as usize, || format!("colour to {color:?}, {count} rectangles"));
    const RENDER_TARGET: u32 = 0x4;
    let desc = record.desc();
    let rtv = host.rtv(0, Some(texture), desc.as_ref());
    let canonical_color = if renderpass_discard_enabled() {
        [
            canonicalize_clear_f32(color[0]),
            canonicalize_clear_f32(color[1]),
            canonicalize_clear_f32(color[2]),
            canonicalize_clear_f32(color[3]),
        ]
    } else {
        *color
    };
    list.before_gpu_work();
    // SAFETY: an open list, a fresh view of a live texture.
    unsafe {
        uses(list, record.resource, RENDER_TARGET);
        if renderpass_discard_enabled() {
            let res_desc = texture.GetDesc();
            if let Some((first, num)) = rtv_discard_range(&res_desc, desc.as_ref(), rects.is_some()) {
                let region = windows::Win32::Graphics::Direct3D12::D3D12_DISCARD_REGION {
                    NumRects: 0,
                    pRects: std::ptr::null(),
                    FirstSubresource: first,
                    NumSubresources: num,
                };
                list.list.DiscardResource(texture, Some(&region));
            }
        }
        list.list.ClearRenderTargetView(rtv, &canonical_color, rects);
    }
}

/// `ClearDepthStencilView(handle, flags, depth, stencil, count, rects)`;
/// flags: 1 depth, 2 stencil.
extern "system" fn clear_dsv(
    this: This,
    handle: u64,
    flags: u32,
    depth: f32,
    stencil: u8,
    count: u32,
    rects: *const Rect,
) {
    let _zone = larp_tracy::zone_fine!("list: clear");
    // SAFETY: the caller owns these rectangles through this call.
    let rects: Option<&[windows::Win32::Foundation::RECT]> = (count > 0 && !rects.is_null()).then(|| {
        unsafe { std::slice::from_raw_parts(rects.cast(), count as usize) }
    });
    static DEFER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if worker_commands(this)
        && *DEFER.get_or_init(|| std::env::var_os("LARP_WORKER_DSV_CLEARS").is_some_and(|v| v == "1"))
        && let Some(record) = crate::descriptor::dsv_record(handle)
    {
        // Take the view and rectangles at the title call. A reused DSV
        // handle or modified RECT array must not affect the replay.
        let rects = rects.map(<[_]>::to_vec);
        hold(this, record.resource);
        record_step(this, move |_, list, _| clear_depth(list, record, flags, depth, stencil, rects.as_deref()));
        return;
    }
    let (Some(list), Some(record)) = (host_list(this), crate::descriptor::dsv_record(handle))
    else {
        return;
    };
    clear_depth(list, record, flags, depth, stencil, rects);
}

fn clear_depth(
    list: &crate::host::HostList,
    record: crate::descriptor::RtvRecord,
    flags: u32,
    depth: f32,
    stencil: u8,
    rects: Option<&[windows::Win32::Foundation::RECT]>,
) {
    use windows::Win32::Graphics::Direct3D12::D3D12_CLEAR_FLAGS;
    list.note_bind_change();
    let (Some(texture), Some(host)) = (
        crate::resource::host_resource(record.resource),
        crate::host::host(),
    ) else {
        return;
    };
    #[cfg(feature = "diagnostics")]
    let count = rects.map_or(0, <[_]>::len);
    #[cfg(feature = "diagnostics")]
    crate::capture::op(std::ptr::from_ref(list) as usize, || {
        // SAFETY: a live resource.
        let d = unsafe { texture.GetDesc() };
        format!(
            "clear depth of {:#x} {}x{} f{} flags {flags:#x} to {depth} stencil {stencil}, {count} rectangles",
            record.resource as usize, d.Width, d.Height, d.Format.0
        )
    });
    #[cfg(feature = "diagnostics")]
    crate::passrec::clear(list, record.resource as usize, || {
        format!("depth flags {flags:#x} to {depth} stencil {stencil}, {count} rectangles")
    });
    const DEPTH_WRITE: u32 = 0x10;
    uses(list, record.resource, DEPTH_WRITE);
    if crate::resource::depth_and_unordered(record.resource) {
        crate::resource::DEPTH_UNORDERED[2].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let desc = record.depth_desc();
    let dsv = host.dsv(texture, desc.as_ref());
    let depth = if renderpass_discard_enabled() || hiz_opt_enabled() {
        canonicalize_clear_f32(depth)
    } else {
        depth
    };
    list.before_gpu_work();
    // SAFETY: an open list, a fresh view of a live texture.
    unsafe {
        if renderpass_discard_enabled() {
            let res_desc = texture.GetDesc();
            for range in dsv_discard_ranges(&res_desc, desc.as_ref(), flags, rects.is_some()).into_iter().flatten() {
                let region = windows::Win32::Graphics::Direct3D12::D3D12_DISCARD_REGION {
                    NumRects: 0,
                    pRects: std::ptr::null(),
                    FirstSubresource: range.0,
                    NumSubresources: range.1,
                };
                list.list.DiscardResource(texture, Some(&region));
            }
        }
        list.list
            .ClearDepthStencilView(dsv, D3D12_CLEAR_FLAGS(flags as i32 & 3), depth, stencil, rects)
    };
}

/// `CopyMemoryToMemoryX(destination, source, size, flags)`: GPU addresses
/// are title memory, copied at submission like buffer copies (if mapped).
extern "system" fn copy_memory(this: This, dst: u64, src: u64, len: u64, _flags: u32) {
    let _zone = larp_tracy::zone_fine!("list: copy memory");
    if let Some(list) = host_list(this) {
        list.note_bind_change();
        if dst != 0
            && src != 0
            && !copy_owned(list, dst, src, len)
        {
            let len = len as usize;
            list.defer(move || {
                if crate::texture::committed(src as *const u8, len)
                    && crate::texture::committed(dst as *const u8, len)
                {
                    // SAFETY: both ranges are committed title memory.
                    unsafe { std::ptr::copy(src as *const u8, dst as *mut u8, len) };
                }
            });
        }
    }
}

/// `DriverHintX(feature, value)`: no hints for the host.
extern "system" fn driver_hint(_: This, _feature: u64, _value: u64) -> u64 {
    0
}

/// `DispatchX` calls since the last report line, by the value of their
/// flags.
#[cfg(feature = "diagnostics")]
static DISPATCH_X: std::sync::Mutex<std::collections::BTreeMap<u32, u64>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Of the `DispatchX` calls with [`USE_THREAD_DIMENSIONS`] that reached the
/// host since the last report line: the threads they asked for and the
/// groups dispatched for them.
#[cfg(feature = "diagnostics")]
static DISPATCH_X_RUN: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// A `DispatchX` call with [`USE_THREAD_DIMENSIONS`] goes to the host: the
/// threads it asked for and the groups dispatched for it.
#[cfg(feature = "diagnostics")]
pub(crate) fn note_dispatch_x(threads: u64, groups: u64) {
    DISPATCH_X_RUN[0].fetch_add(threads, std::sync::atomic::Ordering::Relaxed);
    DISPATCH_X_RUN[1].fetch_add(groups, std::sync::atomic::Ordering::Relaxed);
}

/// The report's line of `DispatchX` calls by flags.
#[cfg(feature = "diagnostics")]
pub(crate) fn dispatch_x_line(frames: f64) {
    let by = std::mem::take(&mut *DISPATCH_X.lock().unwrap_or_else(|e| e.into_inner()));
    let by: Vec<String> = by.iter().map(|(flags, n)| format!("{flags:#x}: {:.1}", *n as f64 / frames)).collect();
    let [threads, groups] =
        [0, 1].map(|k| DISPATCH_X_RUN[k].swap(0, std::sync::atomic::Ordering::Relaxed) as f64 / frames);
    tracing::debug!(
        "  DispatchX calls per frame by their flags: [{}]; those with bit 5 (x y z count threads) that ran asked for \
         {threads:.1} threads and {groups:.1} groups were dispatched (each count divided by the program's group size, \
         rounded up)",
        by.join(", ")
    );
}

/// `COMPUTE_DISPATCH_INITIATOR.USE_THREAD_DIMENSIONS` in `DispatchX`'s
/// flags: x, y and z count threads, not thread groups; such a dispatch
/// runs the groups that hold the threads it counts.
const USE_THREAD_DIMENSIONS: u32 = 1 << 5;

/// `DispatchX(x, y, z, flags)`: a dispatch with the hardware's
/// `COMPUTE_DISPATCH_INITIATOR` bits in `flags` (the ray-tracing builder
/// dispatches this way). Of them [`USE_THREAD_DIMENSIONS`] is followed;
/// bit 15, waves of 32 lanes, is the program's own.
extern "system" fn dispatch_x(this: This, x: u32, y: u32, z: u32, flags: u32) {
    let _zone = larp_tracy::zone_fine!("list: dispatch");
    #[cfg(feature = "diagnostics")]
    {
        *DISPATCH_X.lock().unwrap_or_else(|e| e.into_inner()).entry(flags).or_default() += 1;
    }
    state::dispatch_x(this, x, y, z, flags & USE_THREAD_DIMENSIONS != 0);
}

/// `BeginQuery(heap, type, index)`: an occlusion query runs on the host
/// (`crate::query`).
extern "system" fn begin_query(this: This, heap: This, kind: u32, index: u32) {
    if let Some(host) = host_list(this) {
        crate::query::begin(host, heap, kind, index);
    }
}

/// `EndQuery(heap, type, index)`, likewise.
extern "system" fn end_query(this: This, heap: This, kind: u32, index: u32) {
    if let Some(host) = host_list(this) {
        crate::query::end(host, heap, kind, index);
    }
}

/// `ResolveQueryData(heap, type, first, count, buffer, offset)`: writes
/// each query's result into the buffer once the list has run. Occlusion
/// counts (0) of an occlusion heap are the answers the host counted
/// (`crate::query`), each as it is when this list has run: the lists that
/// counted them ran before it. Otherwise timestamps (type 2) are the GPU
/// clock then; occlusion counts of a heap the layer does not answer say a
/// million samples passed and binary occlusion (1) visible, so nothing is
/// culled by a query.
/// shortcut: timestamps, binary occlusion and pipeline statistics are not
/// run on the host GPU; their results are plausible values, not measured
/// ones (time spans come out as the submission's length). The title
/// resolves none of them.
extern "system" fn resolve_queries(
    this: This,
    heap: This,
    kind: u32,
    first: u32,
    count: u32,
    buffer: This,
    offset: u64,
) {
    let _zone = larp_tracy::zone_fine!("list: resolve queries");
    if let Some(list) = host_list(this) {
        list.note_bind_change();
    }
    use crate::query::{BINARY_OCCLUSION as BINARY, OCCLUSION, PIPELINE_STATISTICS, TIMESTAMP};
    let Some((data, size)) = crate::resource::buffer_bytes(buffer) else {
        return;
    };
    if let Some((answers, at)) = crate::query::resolved(heap, kind, first, count) {
        if offset + at.len() as u64 * 8 > size {
            return;
        }
        if let Some(list) = host_list(this) {
            list.queries().hold(answers);
        }
        for (i, &from) in at.iter().enumerate() {
            // SAFETY: inside the buffer, checked above.
            let to = unsafe { data.add((offset + i as u64 * 8) as usize) };
            defer_write(this, to as u64, Written::Answer(from), 8);
        }
        return;
    }
    let (what, bytes) = match kind {
        OCCLUSION => (Written::Value(1 << 20), 8),
        BINARY => (Written::Value(1), 8),
        TIMESTAMP => (Written::GpuTimestamp, 8),
        PIPELINE_STATISTICS => (Written::Value(0), 88),
        _ => (Written::Value(0), 16),
    };
    if offset + u64::from(count) * bytes > size {
        return;
    }
    for i in 0..u64::from(count) {
        // Wider results are written as 8-byte pieces.
        for piece in 0..bytes / 8 {
            // SAFETY: inside the buffer, checked above.
            let at = unsafe { data.add((offset + i * bytes + piece * 8) as usize) };
            let what = if piece == 0 { what } else { Written::Value(0) };
            defer_write(this, at as u64, what, 8);
        }
    }
}

/// IUnknown 3, object 4, device child 1, allocator 2.
static ALLOCATOR_FUNCTIONS: Table<24> = {
    let mut f = object::d3d12_object(object::missing_table::<ALLOCATOR, 24>());
    f[0] = allocator_query as *const ();
    f[2] = allocator_release as *const ();
    f[7] = object::parent_device as *const (); // 0x38
    f[8] = allocator_reset as *const (); // 0x40
    f[9] = object::ignore as *const (); // 0x48 allocation callback
    Table(f)
};

extern "system" fn set_pipeline(this: This, pipeline: This) {
    let _zone = larp_tracy::zone_fine!("list: set pipeline");
    crate::pipeline::bound(pipeline);
    hold(this, pipeline);
    record(this, move |_, _, state| state.set_pipeline(pipeline));
}

/// Pipeline syncs `(flags, control, address, size)`: the cache
/// write-back or invalidate (vt+0x418 on newer lists) and the wait for
/// earlier work (vt+0x420) of the title's setup lists, and one cache action
/// a list after a texture is created.
/// The title orders no shader write before a read with a sync (it
/// uses barriers). The cache action records nothing (the host's barriers
/// make memory visible).
extern "system" fn sync_cache(this: This, flags: u32, control: u32, _address: u64, _size: u64) {
    #[cfg(feature = "diagnostics")]
    if let Some(list) = host_list(this) {
        crate::barriers::sync_seen(list, true, flags, control, "nothing recorded");
    }
    let _ = (this, flags, control);
}

/// The wait for earlier work of the pipeline syncs ([`sync_cache`]): a
/// global barrier ALL / COMMON to ALL / COMMON (`crate::barriers::sync_wait`).
extern "system" fn sync_wait(this: This, flags: u32, control: u32, _address: u64, _size: u64) {
    if !this.is_null() {
        // SAFETY: the title passes one of our lists.
        unsafe { &*this.cast::<List>() }.syncs.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    if on_worker(this) && !cfg!(feature = "diagnostics") {
        record_step(this, |_, list, _| crate::barriers::sync_wait(list));
        return;
    }
    if let Some(list) = host_list(this) {
        #[cfg(feature = "diagnostics")]
        crate::barriers::sync_seen(list, false, flags, control, "a global barrier ALL>ALL access COMMON>COMMON");
        crate::barriers::sync_wait(list);
        #[cfg(feature = "diagnostics")]
        crate::barriers::title_ordered_indirect(list);
    }
    let _ = (this, flags, control);
}

/// Reset with console flags `(allocator, pipeline, flags)`; the flags only
/// tune the console's command memory.
extern "system" fn reset_x(this: This, allocator: This, pipeline: This, _flags: u32) -> HRESULT {
    reset(this, allocator, pipeline)
}

/// Newer lists' 0x4a0 `(size, alignment) -> pointer`: memory the list
/// owns until it is reset, which the CPU writes and the GPU reads at the
/// same address; null on failure. The title's BVH builder puts
/// its instance descriptions and its per-geometry records there and binds
/// them as root views (and wrote through our old `E_NOTIMPL` as a
/// pointer). The block is ours, from our heap: the list's state is told
/// its range, and a root view bound inside it takes the block's bytes
/// (`crate::draw::State::upload_block`).
extern "system" fn allocate_upload(this: This, size: u32, alignment: u32) -> *mut u8 {
    let _zone = larp_tracy::zone_fine!("list: allocate upload");
    // (both 32 bits wide: the upper halves of their registers are not the title's)
    let (size, align) = (u64::from(size), (alignment as usize).max(16));
    let Some(size_usize) = usize::try_from(size).ok() else {
        return std::ptr::null_mut();
    };
    if this.is_null() || !align.is_power_of_two() {
        return std::ptr::null_mut();
    }
    // SAFETY: the title passes one of our lists.
    let uploads = unsafe { &(*this.cast::<List>()).uploads };
    let at = uploads.lock().unwrap_or_else(|e| e.into_inner()).alloc(size_usize, align);
    if at.is_null() {
        return std::ptr::null_mut();
    }
    let at_u64 = at as u64;
    record(this, move |_, _, s| s.upload_block(at_u64, size));
    at
}

/// Draw state the host has no use for (root signatures: ours come with
/// the pipeline; depth order and shading rate hints): any arguments,
/// nothing returned.
extern "system" fn ignored_state(_: This) {}

/// The title's draw state (decision 0007, step 3), kept for its draws or
/// set on the host list at once. Without a host GPU these do nothing.
mod state {
    use super::{Step, This, packed_steps, record, record_constants, record_packed};
    use crate::draw::{IndexView, VertexView};
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Direct3D12::D3D12_VIEWPORT;

    /// `count` items at `items`, or none.
    fn items<'a, T>(items: *const T, count: u32) -> &'a [T] {
        if items.is_null() || count == 0 {
            return &[];
        }
        // SAFETY: the title passes `count` items.
        unsafe { std::slice::from_raw_parts(items, count as usize) }
    }

    pub(super) extern "system" fn topology(this: This, topology: u32) {
        record(this, move |_, list, s| s.set_topology(list, topology));
    }
    pub(super) extern "system" fn viewports(
        this: This,
        count: u32,
        viewports: *const D3D12_VIEWPORT,
    ) {
        // (Through the draw state, which keeps them for the host list
        // that continues this one after a cut: `State::replay`.)
        let viewports = items(viewports, count).to_vec();
        record(this, move |_, list, s| s.set_viewports(list, &viewports));
    }
    pub(super) extern "system" fn scissors(this: This, count: u32, rects: *const RECT) {
        let rects = items(rects, count).to_vec();
        record(this, move |_, list, s| s.set_scissors(list, &rects));
    }
    pub(super) extern "system" fn blend_factor(this: This, factor: *const [f32; 4]) {
        // SAFETY: the title passes four floats or null.
        let factor = unsafe { factor.as_ref() }.copied();
        record(this, move |_, list, s| s.set_blend_factor(list, factor.as_ref()));
    }
    pub(super) extern "system" fn stencil_ref(this: This, reference: u32) {
        record(this, move |_, list, s| s.set_stencil_ref(list, reference));
    }
    pub(super) extern "system" fn depth_bounds(this: This, min: f32, max: f32) {
        record(this, move |_, list, s| s.set_depth_bounds(list, min, max));
    }
    pub(super) extern "system" fn quad_mask(this: This, mask: u64) {
        record(this, move |_, _, s| s.set_quad_mask(mask));
    }
    pub(super) extern "system" fn heaps(this: This, count: u32, heaps: *const This) {
        let heaps = items(heaps, count).to_vec();
        if super::on_worker(this) {
            for &heap in &heaps {
                super::hold(this, heap);
            }
        }
        record(this, move |_, _, s| s.set_heaps(&heaps));
    }
    pub(super) extern "system" fn compute_table(this: This, slot: u32, handle: u64) {
        let _zone = larp_tracy::zone_fine!("list: table");
        let noted = crate::tablefill::noted(handle);
        if packed_steps() {
            record_packed(this, Step::Table { compute: true, slot, handle, layout: noted });
        } else {
            record(this, move |_, _, s| s.set_table_noted(true, slot, handle, noted));
        }
    }
    pub(super) extern "system" fn graphics_table(this: This, slot: u32, handle: u64) {
        let _zone = larp_tracy::zone_fine!("list: table");
        let noted = crate::tablefill::noted(handle);
        if packed_steps() {
            record_packed(this, Step::Table { compute: false, slot, handle, layout: noted });
        } else {
            record(this, move |_, _, s| s.set_table_noted(false, slot, handle, noted));
        }
    }
    pub(super) extern "system" fn compute_constant(this: This, slot: u32, value: u32, offset: u32) {
        if packed_steps() {
            record_constants(this, true, slot, offset, &[value]);
        } else {
            record(this, move |_, _, s| s.set_constants(true, slot, &[value], offset));
        }
    }
    pub(super) extern "system" fn graphics_constant(
        this: This,
        slot: u32,
        value: u32,
        offset: u32,
    ) {
        if packed_steps() {
            record_constants(this, false, slot, offset, &[value]);
        } else {
            record(this, move |_, _, s| s.set_constants(false, slot, &[value], offset));
        }
    }
    pub(super) extern "system" fn compute_constants(
        this: This,
        slot: u32,
        count: u32,
        values: *const u32,
        offset: u32,
    ) {
        let _zone = larp_tracy::zone_fine!("list: constants");
        record_constants(this, true, slot, offset, items(values, count));
    }
    pub(super) extern "system" fn graphics_constants(
        this: This,
        slot: u32,
        count: u32,
        values: *const u32,
        offset: u32,
    ) {
        let _zone = larp_tracy::zone_fine!("list: constants");
        record_constants(this, false, slot, offset, items(values, count));
    }
    /// Root constant buffer, shader resource and unordered access views.
    pub(super) extern "system" fn compute_view(this: This, slot: u32, address: u64) {
        let _zone = larp_tracy::zone_fine!("list: root view");
        #[cfg(feature = "diagnostics")]
        crate::writers::view(true, slot, address, false);
        if packed_steps() {
            record_packed(this, Step::View { compute: true, slot, address, size: 0 });
        } else {
            record(this, move |_, _, s| s.set_view(true, slot, address, 0));
        }
    }
    pub(super) extern "system" fn graphics_view(this: This, slot: u32, address: u64) {
        let _zone = larp_tracy::zone_fine!("list: root view");
        #[cfg(feature = "diagnostics")]
        crate::writers::view(false, slot, address, false);
        if packed_steps() {
            record_packed(this, Step::View { compute: false, slot, address, size: 0 });
        } else {
            record(this, move |_, _, s| s.set_view(false, slot, address, 0));
        }
    }
    /// The size the engine's setter stored for a root view bound now on
    /// this thread (`crate::rootsize::bound`; 0: none, and always 0 on a
    /// build without the hooks): it goes with the view to the draws that
    /// use it. Diagnostics: the bind is counted, and with
    /// `LARP_WRITERS=1` its binder noted, apart if the hooks are in and
    /// gave no size.
    fn root_size(compute: bool, uav: bool, slot: u32, address: u64) -> u64 {
        let size = crate::rootsize::bound(compute, uav, slot, address);
        #[cfg(feature = "diagnostics")]
        {
            let sizeless = crate::rootsize::is_hooked() && address != 0 && size.is_none();
            crate::writers::view(compute, slot, address, sizeless);
        }
        size.unwrap_or(0)
    }
    /// Root shader resource and unordered access views have entries of
    /// their own: bound as the views above, with the size the engine has
    /// for a shader resource view (`crate::rootsize`).
    pub(super) extern "system" fn compute_srv(this: This, slot: u32, address: u64) {
        let _zone = larp_tracy::zone_fine!("list: root view");
        let size = root_size(true, false, slot, address);
        if packed_steps() {
            record_packed(this, Step::View { compute: true, slot, address, size });
        } else {
            record(this, move |_, _, s| s.set_view(true, slot, address, size));
        }
    }
    pub(super) extern "system" fn graphics_srv(this: This, slot: u32, address: u64) {
        let _zone = larp_tracy::zone_fine!("list: root view");
        let size = root_size(false, false, slot, address);
        if packed_steps() {
            record_packed(this, Step::View { compute: false, slot, address, size });
        } else {
            record(this, move |_, _, s| s.set_view(false, slot, address, size));
        }
    }
    pub(super) extern "system" fn compute_uav(this: This, slot: u32, address: u64) {
        let _zone = larp_tracy::zone_fine!("list: root view");
        let size = root_size(true, true, slot, address);
        if packed_steps() {
            record_packed(this, Step::View { compute: true, slot, address, size });
        } else {
            record(this, move |_, _, s| s.set_view(true, slot, address, size));
        }
    }
    pub(super) extern "system" fn graphics_uav(this: This, slot: u32, address: u64) {
        let _zone = larp_tracy::zone_fine!("list: root view");
        let size = root_size(false, true, slot, address);
        if packed_steps() {
            record_packed(this, Step::View { compute: false, slot, address, size });
        } else {
            record(this, move |_, _, s| s.set_view(false, slot, address, size));
        }
    }
    pub(super) extern "system" fn index_buffer(this: This, view: *const IndexView) {
        let _zone = larp_tracy::zone_fine!("list: index buffer");
        // SAFETY: the title passes a view or null.
        let view = unsafe { view.as_ref() }.copied();
        record(this, move |_, _, s| s.set_index_buffer(view.as_ref()));
    }
    pub(super) extern "system" fn vertex_buffers(
        this: This,
        start: u32,
        count: u32,
        views: *const VertexView,
    ) {
        let _zone = larp_tracy::zone_fine!("list: vertex buffers");
        let views = (!views.is_null()).then(|| items(views, count).to_vec());
        record(this, move |_, _, s| match &views {
            None => s.clear_vertex_buffers(start, count),
            Some(views) => s.set_vertex_buffers(start, views),
        });
    }
    /// `(count, handles, one range, depth)`: with one range, the handles
    /// follow the first at the render target view size (128 bytes).
    pub(super) extern "system" fn targets(
        this: This,
        count: u32,
        handles: *const u64,
        one_range: i32,
        depth: *const u64,
    ) {
        let _zone = larp_tracy::zone_fine!("list: targets");
        // A copy of the handles, on the stack up to the eight targets a
        // list sets at most.
        let mut fixed = [0u64; 8];
        let more: Vec<u64>;
        let handles: &[u64] = if one_range != 0 && !handles.is_null() {
            // SAFETY: the title passes the first handle.
            let first = unsafe { *handles };
            match fixed.get_mut(..count as usize) {
                Some(fixed) => {
                    for (i, h) in fixed.iter_mut().enumerate() {
                        *h = first + 128 * i as u64;
                    }
                    fixed
                }
                None => {
                    more = (0..u64::from(count)).map(|i| first + 128 * i).collect();
                    &more
                }
            }
        } else {
            let given = items(handles, count);
            match fixed.get_mut(..given.len()) {
                Some(fixed) => {
                    fixed.copy_from_slice(given);
                    fixed
                }
                None => {
                    more = given.to_vec();
                    &more
                }
            }
        };
        // SAFETY: the title passes a handle or null.
        let depth = unsafe { depth.as_ref() }.copied().unwrap_or(0);
        let handles = handles.to_vec();
        let views: Vec<_> = handles.iter().map(|&h| crate::descriptor::rtv_record(h)).collect();
        let depth_view = crate::descriptor::dsv_record(depth);
        if super::on_worker(this) {
            for view in views.iter().flatten().chain(depth_view.as_ref()) {
                super::hold(this, view.resource);
            }
        }
        record(this, move |_, list, s| s.set_targets_read(list, &handles, depth, &views, depth_view));
    }
    pub(super) extern "system" fn draw(
        this: This,
        vertices: u32,
        instances: u32,
        first: u32,
        first_instance: u32,
    ) {
        let _zone = larp_tracy::zone_fine!("list: draw");
        let _spike_list = crate::host::spike_diag_timer_list_rec();
        super::count_draw();
        if packed_steps() {
            record_packed(this, Step::Draw { vertices, instances, first, first_instance });
        } else {
            record(this, move |_, list, s| s.draw(list, vertices, instances, first, first_instance));
        }
    }
    pub(super) extern "system" fn dispatch(this: This, x: u32, y: u32, z: u32) {
        let _zone = larp_tracy::zone_fine!("list: dispatch");
        let _spike_list = crate::host::spike_diag_timer_list_rec();
        super::count_dispatch();
        if packed_steps() {
            record_packed(this, Step::Dispatch { x, y, z, threads: false });
        } else {
            record(this, move |_, list, s| s.dispatch(list, x, y, z, false));
        }
    }
    /// `DispatchX`; `threads`: x, y and z count threads.
    pub(super) fn dispatch_x(this: This, x: u32, y: u32, z: u32, threads: bool) {
        let _spike_list = crate::host::spike_diag_timer_list_rec();
        super::count_dispatch();
        if packed_steps() {
            record_packed(this, Step::Dispatch { x, y, z, threads });
        } else {
            record(this, move |_, list, s| s.dispatch(list, x, y, z, threads));
        }
    }
    /// `DispatchMesh(x, y, z)` (the PC method of List6); the title's mesh
    /// programs take `x` groups only.
    pub(super) extern "system" fn dispatch_mesh(this: This, x: u32, y: u32, z: u32) {
        let _zone = larp_tracy::zone_fine!("list: mesh dispatch");
        let _spike_list = crate::host::spike_diag_timer_list_rec();
        super::count_draw();
        if y * z != 1 {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| tracing::warn!(x, y, z, "mesh dispatches: one with y or z groups; only x is run (said once)"));
        }
        if packed_steps() {
            record_packed(this, Step::Mesh(x));
        } else {
            record(this, move |_, list, s| s.dispatch_mesh(list, x));
        }
    }
    /// `DispatchMeshX(x, flags, indirect arguments, payload)`.
    pub(super) extern "system" fn dispatch_mesh_x(
        this: This,
        x: u32,
        _flags: u64,
        indirect: u64,
        _payload: u64,
    ) {
        let _zone = larp_tracy::zone_fine!("list: mesh dispatch");
        super::count_draw();
        if indirect != 0 {
            super::IndirectStep::mesh(indirect).record(this);
            return;
        }
        if packed_steps() {
            record_packed(this, Step::Mesh(x));
        } else {
            record(this, move |_, list, s| s.dispatch_mesh(list, x));
        }
    }
    pub(super) extern "system" fn draw_indexed(
        this: This,
        indices: u32,
        instances: u32,
        first: u32,
        base: i32,
        first_instance: u32,
    ) {
        let _zone = larp_tracy::zone_fine!("list: draw");
        super::count_draw();
        if packed_steps() {
            record_packed(this, Step::Indexed { indices, instances, first, base, first_instance });
        } else {
            record(this, move |_, list, s| s.draw_indexed(list, indices, instances, first, base, first_instance));
        }
    }
}

fn count_draw() {
    // Only the debug report of attempted commands reads these counters.
    // Leave the native-frame and optional card timing measurements alone.
    if cfg!(feature = "diagnostics") { DRAWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }
    crate::framewaits::happened(crate::framewaits::Then::Draw);
}

struct IndirectStep {
    signature: usize,
    arguments: u64,
    counter: Option<u64>,
    arg: [u32; 4],
    stride: u32,
    max: u32,
}

impl IndirectStep {
    fn mesh(arguments: u64) -> Self {
        Self { signature: 0, arguments, counter: None, arg: [crate::indirect::MESH_X, 0, 0, 0], stride: 16, max: 1 }
    }

    fn record(self, this: This) {
        if packed_steps() {
            record_packed(this, Step::Indirect(self));
        } else {
            record(this, move |_, list, state| self.run(list, state));
        }
    }

    fn run(self, list: &crate::host::HostList, state: &mut crate::draw::State) {
        const DISPATCH: u32 = 2;
        const DISPATCH_SINGLE: u32 = 105;
        let kind = if self.arg[0] == DISPATCH_SINGLE { DISPATCH } else { self.arg[0] };
        let ran = state.execute_indirect(list, (kind, self.stride, self.max), self.arguments, self.counter);
        if kind != DISPATCH {
            state.queried(list, ran);
        }
        if !ran {
            dropped_indirect(
                self.signature, self.stride, &[self.arg], self.max, Some(self.arguments), self.counter.is_some(),
            );
        }
    }
}

#[test]
fn mesh_x_uses_one_console_record() {
    let step = IndirectStep::mesh(0x1234_5678_9abc_def0);
    assert_eq!(step.arguments, 0x1234_5678_9abc_def0);
    assert_eq!((step.arg, step.stride, step.max, step.counter), ([107, 0, 0, 0], 16, 1, None));
}

/// `ExecuteIndirect(signature, max count, arguments, offset, count buffer,
/// offset)`. The title's signatures (title+0x2479466)
/// hold one argument each: draw (stride 16), indexed draw (20), dispatch
/// (12), mesh dispatch (12), and the console's single-pass dispatch, type
/// 105 (stride 12: the three group counts; its flags live in the
/// signature, the title passes none), run as a plain dispatch. They run
/// through the host's indirect execution (`State::execute_indirect`).
/// shortcut: signatures that change root arguments are dropped (logged
/// once per signature).
extern "system" fn execute_indirect(
    this: This,
    signature: This,
    max: u32,
    arguments: This,
    offset: u64,
    count: This,
    count_offset: u64,
) {
    let _zone = larp_tracy::zone_draw!("list: ExecuteIndirect");
    count_draw();
    let Some((stride, args)) = crate::signature::layout(signature) else {
        return;
    };
    let address = crate::resource::buffer_bytes(arguments).map(|(p, _)| p as u64 + offset);
    let counter = crate::resource::buffer_bytes(count).map(|(p, _)| p as u64 + count_offset);
    if let ([arg], Some(address)) = (args, address)
        && (count.is_null() || counter.is_some())
    {
        hold(this, arguments);
        hold(this, count);
        let step = IndirectStep {
            signature: signature as usize,
            arguments: address,
            counter,
            arg: *arg,
            stride,
            max,
        };
        step.record(this);
        return;
    }
    #[cfg(feature = "diagnostics")]
    crate::pipeline::note_why(format!(
        "indirect signature {args:?}: arguments in a buffer {}, count in a buffer {}",
        address.is_some(),
        count.is_null() || counter.is_some()
    ));
    dropped_indirect(signature as usize, stride, args, max, address, !count.is_null());
}

/// An indirect execution the host could not run: counted, and logged once
/// per signature.
fn dropped_indirect(signature: usize, stride: u32, args: &[[u32; 4]], max: u32, address: Option<u64>, counted: bool) {
    INDIRECT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    static SEEN: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&signature) {
        seen.push(signature);
        tracing::warn!(
            stride,
            ?args,
            max,
            address = ?address.map(|a| format!("{a:#x}")),
            counted,
            "indirect execution: dropped (said once per signature)"
        );
    }
}

/// Indirect executions dropped since the last call.
pub(crate) fn take_indirect() -> u64 {
    INDIRECT.swap(0, std::sync::atomic::Ordering::Relaxed)
}
static INDIRECT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn count_dispatch() {
    if cfg!(feature = "diagnostics") { DISPATCHES.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }
}
static DRAWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static DISPATCHES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Draws (any kind, mesh and indirect included) and compute dispatches
/// recorded since the last call.
pub(crate) fn take_counts() -> (u64, u64) {
    use std::sync::atomic::Ordering::Relaxed;
    (DRAWS.swap(0, Relaxed), DISPATCHES.swap(0, Relaxed))
}

/// A GPU wait for a memory value: the list's commands after it run when
/// the value at `address` compares as asked with `reference`. Only
/// 32-bit waits mask the observed word.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ValueWait {
    address: u64,
    comparison: u32,
    reference: u64,
    mask: Option<u32>,
}

impl ValueWait {
    /// Whether the memory holds what is waited for now.
    /// shortcut: the comparison codes are taken to be the comparison
    /// functions' (1 never .. 8 always, value against reference); one not
    /// known counts as met, and so does memory that is not mapped.
    ///
    /// The value is read through the kernel, which reports memory that is
    /// not there instead of faulting (as the copies of title memory are
    /// read, `crate::host::copy_mapped`). Asking Windows first whether the
    /// memory is committed (`VirtualQuery`) walks the page tables to the
    /// end of the region: the title keeps these values in a 1.1 GB
    /// allocation (0xd00000000), where one question took about 8 ms, and a
    /// queue asks at every submission and every signal, for each queue that
    /// stands at a wait (the title has five queues). That was
    /// 1.0-2.2 s of every cutscene frame on the thread that submits (several
    /// runs: "between its submissions ... kernel"; 47 of 110 looks at
    /// that thread in one run found it in this question).
    pub(crate) fn met(&self) -> bool {
        #[cfg(feature = "diagnostics")]
        let started = std::time::Instant::now();
        let met = self.holds();
        #[cfg(feature = "diagnostics")]
        {
            use crate::copystat::{C, add};
            add(C::WaitChecks, 1);
            add(C::WaitCheckNs, started.elapsed().as_nanos() as u64);
        }
        met
    }

    fn holds(&self) -> bool {
        let (address, bytes) = self.place();
        if address == 0 {
            return true;
        }
        // The low `bytes` bytes; the rest stays zero.
        let mut raw = [0u8; 8];
        if !crate::host::read_into(address as *const u8, &mut raw[..bytes]) {
            return true;
        }
        self.holds_for(u64::from_le_bytes(raw))
    }

    /// The raw value at the address now, if the memory is there: for the
    /// stall report.
    pub(crate) fn now(&self) -> Option<u64> {
        let (address, bytes) = self.place();
        let mut raw = [0u8; 8];
        (address != 0 && crate::host::read_into(address as *const u8, &mut raw[..bytes]))
            .then(|| u64::from_le_bytes(raw))
    }

    /// Where the value waited for is: address and bytes.
    pub(crate) fn place(&self) -> (usize, usize) {
        (self.address as usize, if self.mask.is_some() { 4 } else { 8 })
    }

    /// Whether the wait is met with `value` at its address.
    pub(crate) fn holds_for(&self, value: u64) -> bool {
        let value = self.mask.map_or(value, |mask| u64::from(value as u32 & mask));
        let reference = self.reference;
        match self.comparison {
            1 => false,
            2 => value < reference,
            3 => value == reference,
            4 => value <= reference,
            5 => value > reference,
            6 => value != reference,
            7 => value >= reference,
            _ => true,
        }
    }
}

fn wait_for(this: This, address: u64, comparison: u32, reference: u64, mask: Option<u32>) {
    let _zone = larp_tracy::zone_fine!("list: wait for a memory value");
    let wait = ValueWait {
        address,
        comparison,
        reference,
        mask,
    };
    static SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 12 {
        tracing::debug!(
            address = format_args!("{address:#x}"),
            comparison,
            reference,
            ?mask,
            met = wait.met(),
            "command lists: a list waits for a memory value"
        );
    }
    #[cfg(feature = "diagnostics")]
    if let Some(host) = host_list(this) {
        crate::capture::op(std::ptr::from_ref(host) as usize, || {
            format!(
                "WAIT VALUE at {address:#x} comparison {comparison} reference {reference:#x} mask {mask:#x?} met {}",
                wait.met()
            )
        });
    }
    // The list is cut here, and the wait stands before what follows.
    cut(this, wait);
}
extern "system" fn wait_value(
    this: This,
    address: u64,
    comparison: u32,
    reference: u32,
    mask: u32,
    _flags: u32,
) {
    wait_for(this, address, comparison, u64::from(reference), Some(mask));
}
extern "system" fn wait_value64(
    this: This,
    address: u64,
    comparison: u32,
    reference: u64,
    _flags: u32,
) {
    wait_for(this, address, comparison, reference, None);
}

/// Keep batch ordering inside the selected lighting lists. Diagnostics
/// and whole-title deferral continue to use the synchronous path.
#[inline]
fn worker_commands(this: This) -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    !cfg!(feature = "diagnostics") && on_worker(this) && !deferred()
        // SAFETY: on_worker checked a live title list.
        && unsafe { (*this.cast::<List>()).host.is_some() }
        && *ON.get_or_init(|| std::env::var_os("LARP_LIGHTING_COMMANDS").is_none_or(|v| v == "1"))
}

#[inline]
fn worker_batches(this: This) -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    worker_commands(this) && *ON.get_or_init(|| std::env::var_os("LARP_LIGHTING_BATCHES").is_some_and(|v| v == "1"))
}

/// The enhanced barriers `(group count, groups)`: the title's barrier
/// groups, PC `D3D12_BARRIER_GROUP`s of buffer and texture barriers,
/// passed to the host: the buffer barriers as global barriers with their
/// syncs and accesses, the texture barriers on the textures' host copies,
/// which are in the layouts the title states (`crate::barriers`).
extern "system" fn barrier_groups(this: This, count: u32, groups: *const u8) {
    let _zone = larp_tracy::zone_fine!("list: barrier groups");
    // Diagnostics: counted.
    #[cfg(feature = "diagnostics")]
    if count > 0 {
        crate::copystat::add(crate::copystat::C::WaitsForGroups, 1);
    }
    if count > 0 && worker_commands(this)
        && let Some(saved) = crate::barriers::SavedGroups::capture(count, groups, |resource| hold(this, resource))
    {
        record_step(this, move |_, list, _| {
            list.note_bind_change();
            saved.record(list);
        });
        return;
    }
    if count > 0
        && let Some(list) = host_list(this)
    {
        list.note_bind_change();
        let _orders = crate::barriers::title_groups(list, count, groups);
        #[cfg(feature = "diagnostics")]
        if _orders {
            crate::barriers::title_ordered_indirect(list);
        }
    }
}

/// The bottom-of-pipe value writes `(address, value, flush, flags)`, 32 and
/// 64 bits: made when the work recorded before them has run. Flag 1 writes
/// the GPU timestamp instead (64-bit form), flag 2 the system timestamp.
///
/// A value write into memory a value wait has named ends its host list
/// there ([`end_at_write`]): a queue waiting for it goes on when the work
/// recorded before it has run. Every write is stored in title memory when
/// its flight has run, later than its place and never earlier; for the
/// others that is all there is, which none of their readers can tell: no
/// queue waits for them, and the title's CPU reads them without a fence
/// (the clocks a few frames later for its frame statistics, the
/// watchdog's location markers at a crash).
extern "system" fn write32(this: This, address: u64, value: u32, _flush: u32, _flags: u32) {
    crate::queues::write(crate::queues::WRITE_VALUE32);
    value_written(this, address, u64::from(value));
    write_value(this, address, Written::Value(u64::from(value)), 4);
}
extern "system" fn write64(this: This, address: u64, value: u64, _flush: u32, flags: u32) {
    const GPU_TIMESTAMP: u32 = 1;
    const SYSTEM_TIMESTAMP: u32 = 2;
    let what = match flags {
        GPU_TIMESTAMP => Written::GpuTimestamp,
        SYSTEM_TIMESTAMP => Written::SystemTimestamp,
        _ => Written::Value(value),
    };
    crate::queues::write(match what {
        Written::GpuTimestamp => crate::queues::WRITE_GPU_CLOCK,
        Written::SystemTimestamp => crate::queues::WRITE_SYSTEM_CLOCK,
        _ => crate::queues::WRITE_VALUE64,
    });
    if let Written::Value(value) = what {
        value_written(this, address, value);
        write_value(this, address, what, 8);
    } else {
        defer_write(this, address, what, 8);
    }
}

/// A bottom-of-pipe value write: at its place if a value wait has named
/// its memory ([`end_at_write`]), else when its flight has run. Only where
/// submissions are sent ahead (`crate::host::late`): a submission that
/// runs at once has nothing in the air for a queue to wait behind.
fn write_value(this: This, address: u64, what: Written, bytes: usize) {
    if address != 0 && crate::host::late() && (worker_commands(this) || host_list(this).is_some())
        && waited(address, bytes)
    {
        crate::queues::write(crate::queues::WRITE_WAITED);
        end_at_write(this, address, what, bytes);
        return;
    }
    defer_write(this, address, what, bytes);
}

/// The title wrote a value at the bottom of the pipe (not a timestamp, not
/// a query result): listed (diagnostics).
fn value_written(this: This, address: u64, value: u64) {
    let _zone = larp_tracy::zone_fine!("list: write a value");
    if address == 0 || this.is_null() {
        return;
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = value;
    #[cfg(feature = "diagnostics")]
    if let Some(host) = host_list(this) {
        crate::capture::op(std::ptr::from_ref(host) as usize, || {
            format!("WRITE VALUE at {address:#x} value {value:#x}")
        });
    }
}

fn defer_write(this: This, address: u64, what: Written, bytes: usize) {
    if address == 0 {
        return;
    }
    if worker_commands(this) {
        // Observe destination ownership at the title call. Only the append
        // to this list's completion writes belongs in the ordered stream.
        if prepare_write(address, bytes) {
            record_step(this, move |_, list, _| list.defer_write(address as *mut u8, what, bytes));
        }
        return;
    }
    if let Some(list) = host_list(this) {
        defer_write_on(list, address, what, bytes);
        return;
    }
    let _ = this;
    // Without a host GPU nothing runs later: write now.
    what.write(address as *mut u8, bytes);
}

/// [`defer_write`] into host list `list`.
fn defer_write_on(list: &crate::host::HostList, address: u64, what: Written, bytes: usize) {
    if prepare_write(address, bytes) {
        list.defer_write(address as *mut u8, what, bytes);
    }
}

fn prepare_write(address: u64, bytes: usize) -> bool {
    // At a piece's address (`crate::pieces`): not memory; refused (counted).
    if crate::pieces::holds(address, bytes as u64) {
        crate::pieces::refused(crate::pieces::Refused::ListWrite, address, bytes as u64);
        return false;
    }
    // Into a buffer object of `crate::bufobj`'s class: it leaves the
    // class (the write lands in title memory).
    crate::bufobj::destination(address as usize, bytes);
    // Into memory the GPU owns: its host copy does not see it (said
    // once, counted).
    if crate::regions::touches_owned(address as usize, bytes) {
        crate::regions::refused(crate::regions::Refused::Write, address as usize, bytes);
    }
    true
}

/// The list methods by their slot in older titles' lists (the 2020-era
/// layout): IUnknown 3, object 4, device child 1, list 1, graphics list 96
/// (59 as on PC, then console ones), then versions 1-6 (6 + 1 + 1 + 11 + 3
/// + 13): 140 slots.
const METHODS: [(usize, *const ()); 52] = [
    (0, list_query as *const ()),
    (2, list_release as *const ()),
    (7, object::parent_device as *const ()),      // 0x38
    (8, list_type as *const ()),                  // 0x40
    (9, close as *const ()),                      // 0x48
    (10, reset as *const ()),                     // 0x50
    (12, state::draw as *const ()),               // 0x60 instanced
    (13, state::draw_indexed as *const ()),       // 0x68 indexed
    (14, state::dispatch as *const ()),           // 0x70
    (15, copy_buffer_region as *const ()),        // 0x78
    (16, copy_texture_region as *const ()),       // 0x80
    (17, copy_resource as *const ()),             // 0x88
    (19, resolve as *const ()),                   // 0x98
    (20, state::topology as *const ()),           // 0xa0
    (21, state::viewports as *const ()),          // 0xa8
    (22, state::scissors as *const ()),           // 0xb0
    (23, state::blend_factor as *const ()),       // 0xb8
    (24, state::stencil_ref as *const ()),        // 0xc0
    (25, set_pipeline as *const ()),              // 0xc8
    (26, barrier as *const ()),                   // 0xd0
    (32, state::heaps as *const ()),              // 0x100
    (33, ignored_state as *const ()),             // 0x108 compute root signature
    (34, ignored_state as *const ()),             // 0x110 graphics root signature
    (35, state::compute_table as *const ()),      // 0x118
    (36, state::graphics_table as *const ()),     // 0x120
    (37, state::compute_constant as *const ()),   // 0x128
    (38, state::graphics_constant as *const ()),  // 0x130
    (39, state::compute_constants as *const ()),  // 0x138
    (40, state::graphics_constants as *const ()), // 0x140
    (41, state::compute_view as *const ()),       // 0x148 CBV
    (42, state::graphics_view as *const ()),      // 0x150 CBV
    (43, state::compute_srv as *const ()),        // 0x158 SRV
    (44, state::graphics_srv as *const ()),       // 0x160 SRV
    (45, state::compute_uav as *const ()),        // 0x168 UAV
    (46, state::graphics_uav as *const ()),       // 0x170 UAV
    (47, state::index_buffer as *const ()),       // 0x178
    (48, state::vertex_buffers as *const ()),     // 0x180
    (50, state::targets as *const ()),            // 0x190
    (51, clear_dsv as *const ()),                 // 0x198
    (52, clear_rtv as *const ()),                 // 0x1a0
    (59, execute_indirect as *const ()),          // 0x1d8 indirect
    (60, copy_memory as *const ()),               // 0x1e0
    (68, state::depth_bounds as *const ()),       // 0x220 depth bounds
    (69, write32 as *const ()),                   // 0x228
    (70, write64 as *const ()),                   // 0x230
    (71, wait_value as *const ()),                // 0x238, 32 bits
    (72, wait_value64 as *const ()),              // 0x240, 64 bits
    (73, ignored_state as *const ()),             // 0x248 pixel shader depth order
    (83, copy_texture_region_x as *const ()),     // 0x298
    (84, copy_resource_x as *const ()),           // 0x2a0
    (124, ignored_state as *const ()),            // 0x3e0 shading rate
    (127, state::dispatch_mesh as *const ()),     // 0x3f8 mesh dispatch
];
/// The rest of [`METHODS`], kept apart only to stay readable.
const MORE_METHODS: [(usize, *const ()); 9] = [
    (28, begin_query as *const ()),            // 0xe0 BeginQuery
    (29, end_query as *const ()),              // 0xe8 EndQuery
    (30, resolve_queries as *const ()),        // 0xf0
    (78, dispatch_x as *const ()),             // 0x270
    (98, state::dispatch_mesh_x as *const ()), // 0x310
    (99, driver_hint as *const ()),            // 0x318
    // Pipeline syncs, 0x408 and 0x410 (0x418 and 0x420 on newer lists):
    // a cache action, a wait for earlier work.
    (129, sync_cache as *const ()),
    (130, sync_wait as *const ()),
    (137, reset_x as *const ()), // 0x448
];

/// Newer titles' lists have two more methods in the console part of the
/// base list, after the clears (0x198/0x1a0 as before) and before
/// ExecuteIndirect, which moved from 0x1d8 to 0x1e8: every slot from 0x1d8
/// on is two later (taken here as starting exactly at 0x1d8). Inferred from
/// The title's call shapes: ExecuteIndirect 0x1e8, bottom-of-pipe
/// writes 0x238/0x240, waits 0x248/0x250, depth bounds 0x230, shading rate
/// 0x3f0/0x400, syncs 0x418/0x420, ResetX 0x458 (asserts on failure).
const fn newer_slot(slot: usize) -> usize {
    if slot >= 59 { slot + 2 } else { slot }
}

/// Methods only newer titles' lists have. 0x490: the enhanced barrier
/// `(group count, groups)`, with 16-byte groups `(type, count, barriers)`
/// and 40-byte buffer barriers (title+0x95e0 builds them). 0x470 `(u64)`:
/// the quad sample mask, sixteen bits of sample enables for each pixel of a
/// 2 x 2 quad, in place of the pipeline's sample mask until the next
/// pipeline set; the title sends it from its state flush before a draw, and
/// fades entities and cross-fades levels of detail with it.
/// Kept by the draw state
/// (`crate::draw::State::set_quad_mask`), which draws with a pipeline's
/// variant that kills the pixels it leaves out.
const NEWER_METHODS: [(usize, *const ()); 3] = [
    (142, state::quad_mask as *const ()),
    (146, barrier_groups as *const ()),
    (148, allocate_upload as *const ()),
];

const fn list_table(newer: bool) -> [*const (); 160] {
    let mut f = object::d3d12_object(object::missing_table::<LIST, 160>());
    let mut i = 0;
    while i < METHODS.len() + MORE_METHODS.len() {
        let (slot, method) = if i < METHODS.len() {
            METHODS[i]
        } else {
            MORE_METHODS[i - METHODS.len()]
        };
        f[if newer { newer_slot(slot) } else { slot }] = method;
        i += 1;
    }
    let mut i = 0;
    while newer && i < NEWER_METHODS.len() {
        f[NEWER_METHODS[i].0] = NEWER_METHODS[i].1;
        i += 1;
    }
    f
}

/// Every slot up to the limit exists and logs, for the methods newer
/// titles add.
static LIST_FUNCTIONS: Table<160> = Table(list_table(false));
static NEWER_LIST_FUNCTIONS: Table<160> = Table(list_table(true));

#[cfg(test)]
mod wait_tests;
