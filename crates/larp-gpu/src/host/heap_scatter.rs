//! Batch small independent writes to the fed heap into compute dispatches.
//! The copy worker also submits these commands and keeps both GPU queues in
//! one order through the general copy fence. The separate opt-in ordered path
//! uses the graphics upload batch, including every irregular fallback.

use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Graphics::{Direct3D::ID3DBlob, Direct3D::Fxc::D3DCompile, Direct3D12::*};
use windows::core::Interface;

use super::{CopyRef, Host, Pool, transition};

const MIN_COPIES: usize = 64;
const MAX_COPIES: usize = 32_768;
const MAX_REGION: u64 = 4096;
const MAX_SLOTS: usize = 8;

const SHADER: &str = r#"
cbuffer Params : register(b0) { uint first_entry; };
ByteAddressBuffer entries : register(t0);
ByteAddressBuffer source : register(t1);
RWByteAddressBuffer destination : register(u0);

[numthreads(64, 1, 1)]
void main(uint3 group : SV_GroupID, uint lane : SV_GroupIndex) {
    uint3 entry = entries.Load3((first_entry + group.x) * 12);
    for (uint i = lane; i < entry.z; i += 64) {
        uint offset = i * 4;
        destination.Store(entry.y + offset, source.Load(entry.x + offset));
    }
}
"#;

// Pack up to eight upload arenas into a single dispatch. Each group
// selects one root descriptor uniformly. The low 16 bits are a count
// of DWORDs, never above MAX_REGION / 4.
const PACKED_SHADER: &str = r#"
cbuffer Params : register(b0) { uint first_entry; };
ByteAddressBuffer entries : register(t0);
ByteAddressBuffer s0 : register(t1);
ByteAddressBuffer s1 : register(t2);
ByteAddressBuffer s2 : register(t3);
ByteAddressBuffer s3 : register(t4);
ByteAddressBuffer s4 : register(t5);
ByteAddressBuffer s5 : register(t6);
ByteAddressBuffer s6 : register(t7);
ByteAddressBuffer s7 : register(t8);
RWByteAddressBuffer destination : register(u0);

uint fetch(uint slot, uint at) {
    [branch] switch (slot) {
        case 0: return s0.Load(at);
        case 1: return s1.Load(at);
        case 2: return s2.Load(at);
        case 3: return s3.Load(at);
        case 4: return s4.Load(at);
        case 5: return s5.Load(at);
        case 6: return s6.Load(at);
        default: return s7.Load(at);
    }
}
[numthreads(32, 1, 1)]
void main(uint3 group : SV_GroupID, uint lane : SV_GroupIndex) {
    uint3 entry = entries.Load3((first_entry + group.x) * 12);
    for (uint i = lane; i < (entry.z & 65535u); i += 32) {
        uint offset = i * 4;
        destination.Store(entry.y + offset, fetch(entry.z >> 16, entry.x + offset));
    }
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    source: u32,
    destination: u32,
    words: u32,
}

struct Slot {
    number: u64,
    list: ID3D12GraphicsCommandList,
    allocator: ID3D12CommandAllocator,
    commands: ID3D12Resource,
    mapped: usize,
}

pub(super) struct Scatter {
    queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    order: AtomicU64,
    signature: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    slots: Mutex<Vec<Slot>>,
}

// SAFETY: all D3D12 objects are free-threaded. Only the ordered copy
// worker records, with the mapped buffers and lists serialized by slots.
unsafe impl Send for Scatter {}
unsafe impl Sync for Scatter {}

static SCATTER: OnceLock<Option<Scatter>> = OnceLock::new();

pub(super) fn open(host: &Host) {
    if ordered_requested() && crate::perf_flags::opt_copy_batch() {
        match Ordered::new(host) {
            Ok(kernel) => {
                let _ = ORDERED.set(kernel);
                tracing::info!(gpu_upload = ordered_local(), "graphics queue: ordered fed-heap uploads");
            }
            Err(error) => tracing::warn!(%error, "ordered fed-heap scatter unavailable, keeping DMA"),
        }
        return;
    }
    if !std::env::var_os("LARP_HEAP_SCATTER").is_some_and(|value| value == "1") {
        return;
    }
    SCATTER.get_or_init(|| match Scatter::new(host) {
        Ok(scatter) => {
            tracing::info!("copy queue: initialized GPU fed-heap scatter");
            Some(scatter)
        }
        Err(error) => {
            tracing::warn!(%error, "copy queue: GPU fed-heap scatter unavailable");
            None
        }
    });
}

pub(super) fn get() -> Option<&'static Scatter> {
    SCATTER.get().and_then(Option::as_ref)
}

/// Rejects all writes in an overlapping connected interval component.
/// Indices retain their input identity. Empty writes stay in the copy path.
fn partition(count: usize, range: impl Fn(usize) -> (u64, u64, u64), mask: &mut Vec<bool>) -> usize {
    mask.clear();
    mask.resize(count, false);
    let mut order: Vec<_> = (0..count).map(|index| {
        let (start, length, _) = range(index);
        (start, start.saturating_add(length), index)
    }).collect();
    order.sort_unstable();
    let mut selected = 0;
    let mut first = 0;
    while first < order.len() {
        let (start, mut limit, index) = order[first];
        let mut next = first + 1;
        while next < order.len() && order[next].0 < limit {
            limit = limit.max(order[next].1);
            next += 1;
        }
        let (_, length, offset) = range(index);
        if next == first + 1 && (1..=MAX_REGION).contains(&length) && (start | length) & 3 == 0
            && limit <= u64::from(u32::MAX) && offset & 3 == 0
            && offset.saturating_add(length) <= u64::from(u32::MAX)
        {
            mask[index] = true;
            selected += 1;
        }
        first = next;
    }
    selected
}

pub(super) fn split(copies: &[CopyRef<'_>], mask: &mut Vec<bool>) -> bool {
    // The caller passes only fed-heap copies into one destination.
    if !(MIN_COPIES..=MAX_COPIES).contains(&copies.len()) {
        return false;
    }
    let inspect = larp_tracy::zone!("copy queue: partition heap scatter");
    // Leave zero-sized or invalid ranges to the original buffer planner.
    if copies.iter().any(|copy| copy.len == 0 || copy.at.checked_add(copy.len).is_none()) {
        return false;
    }
    let selected = partition(copies.len(), |i| {
        let copy = &copies[i];
        (copy.at, copy.len, copy.offset)
    }, mask);
    inspect.text(format_args!("heap={} scatter={selected}", copies.len()));
    selected >= MIN_COPIES
}

impl Scatter {
    fn new(host: &Host) -> windows::core::Result<Self> {
        // SAFETY: creates independent objects on the existing host device.
        unsafe {
            let queue: ID3D12CommandQueue = host.device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_COMPUTE,
                ..Default::default()
            })?;
            let fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            super::name(&queue, || "fed-heap scatter".into());
            let (signature, pipeline) = make_pipeline(host, false)?;
            let mut slots = Vec::with_capacity(MAX_SLOTS);
            for _ in 0..MAX_SLOTS {
                let allocator: ID3D12CommandAllocator = host.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COMPUTE)?;
                let list: ID3D12GraphicsCommandList = host.device.CreateCommandList(
                    0, D3D12_COMMAND_LIST_TYPE_COMPUTE, &allocator, None,
                )?;
                list.Close()?;
                let bytes = (MAX_COPIES * size_of::<Entry>()) as u64;
                let (commands, mapped) = host.upload_buffer(Pool::FedHeap, bytes).ok_or_else(windows::core::Error::empty)?;
                slots.push(Slot { number: 0, list, allocator, commands, mapped: mapped as usize });
            }
            Ok(Self { queue, fence, order: AtomicU64::new(0), signature, pipeline, slots: Mutex::new(slots) })
        }
    }

    pub(super) fn submit(&self, copy_queue: &ID3D12CommandQueue, list: ID3D12CommandList) {
        let _zone = larp_tracy::zone!("copy queue: submit heap scatter");
        // The copy worker owns this sequence. All preceding DMA, including
        // this job's fallback, runs before scatter. Later DMA and the job's
        // published general fence run after it.
        let before = self.order.fetch_add(2, Ordering::Relaxed) + 1;
        let after = before + 1;
        // SAFETY: both queues and the fence are live. The closed compute
        // list and its resources stay live through the dependent submission.
        let sent = unsafe {
            (|| -> windows::core::Result<()> {
                copy_queue.Signal(&self.fence, before)?;
                self.queue.Wait(&self.fence, before)?;
                self.queue.ExecuteCommandLists(&[Some(list)]);
                self.queue.Signal(&self.fence, after)?;
                copy_queue.Wait(&self.fence, after)
            })()
        };
        if let Err(error) = sent {
            super::fail(format_args!("the copy queues could not be ordered around heap scatter ({error})"));
        }
    }

    /// Record only the validated scatter subset. None leaves every copy to
    /// the normal recorder. Slots stay live until the dependent submission
    /// lands, with no allocation or fence wait if they are all occupied.
    pub(super) fn record(
        &self,
        number: u64,
        copies: &[CopyRef<'_>],
        mask: &[bool],
    ) -> Option<ID3D12CommandList> {
        let _zone = larp_tracy::zone!("copy queue: record heap scatter");
        let destination = copies.first()?.to;
        let mut sources: Vec<_> = copies.iter().zip(mask).filter_map(|(copy, &take)| take.then_some(copy)).collect();
        sources.sort_unstable_by_key(|copy| (copy.from.as_raw() as usize, copy.offset));
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let finished = super::finished();
        let slot = slots.iter_mut().find(|slot| slot.number <= finished)?;
        // SAFETY: this slot is exclusively ours and FINISHED is beyond its
        // last dependent GPU use. All copies are in-bounds and disjoint;
        // their buffers and upload slices belong to the original submission.
        let result = unsafe {
            (|| -> windows::core::Result<ID3D12CommandList> {
                slot.allocator.Reset()?;
                slot.list.Reset(&slot.allocator, &self.pipeline)?;
                let list = &slot.list;
                let target = destination.GetGPUVirtualAddress();
                list.ResourceBarrier(&[transition(destination,
                    D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
                list.SetComputeRootSignature(&self.signature);
                list.SetComputeRootShaderResourceView(1, slot.commands.GetGPUVirtualAddress());
                list.SetComputeRootUnorderedAccessView(3, target);
                let mapped = slot.mapped as *mut Entry;
                let order_writes = D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                            pResource: std::mem::transmute_copy(destination),
                        }),
                    },
                    ..Default::default()
                };
                let mut first = 0;
                for source in sources.chunk_by(|a, b| a.from.as_raw() == b.from.as_raw()) {
                    for (index, copy) in source.iter().enumerate() {
                        mapped.add(first + index).write(Entry {
                            source: copy.offset as u32, destination: copy.at as u32, words: (copy.len / 4) as u32,
                        });
                    }
                    if first != 0 {
                        list.ResourceBarrier(std::slice::from_ref(&order_writes));
                    }
                    list.SetComputeRootShaderResourceView(2, source[0].from.GetGPUVirtualAddress());
                    list.SetComputeRoot32BitConstant(0, first as u32, 0);
                    list.Dispatch(source.len() as u32, 1, 1);
                    first += source.len();
                }
                list.ResourceBarrier(&[transition(destination,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON)]);
                list.Close()?;
                list.cast()
            })()
        };
        match result {
            Ok(list) => {
                slot.number = number;
                Some(list)
            }
            Err(error) => {
                // A list that failed to close is unusable. Leave other slots
                // available and fall back for every copy in this batch.
                slot.number = u64::MAX;
                tracing::warn!(%error, "copy queue: could not record a GPU scatter list");
                None
            }
        }
    }
}


fn make_pipeline(host: &Host, packed: bool) -> windows::core::Result<(ID3D12RootSignature, ID3D12PipelineState)> {
    use super::{root_param_constants, root_param_descriptor, root_signature_from_params};
    // SAFETY: the bytecode and root signature remain live through creation.
    unsafe {
        let mut params = vec![
            root_param_constants(0, 1),
            root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, 0),
            root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, 1),
            root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
        ];
        let shader = if packed {
            params.extend((2..=8).map(|r| root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, r)));
            PACKED_SHADER
        } else {
            SHADER
        };
        let signature = root_signature_from_params(&host.device, &params)?;
        let mut code: Option<ID3DBlob> = None;
        D3DCompile(shader.as_ptr().cast(), shader.len(), windows::core::s!("fed-heap scatter"),
            None, None, windows::core::s!("main"), windows::core::s!("cs_5_1"),
            0, 0, &mut code, None)?;
        let code = code.ok_or_else(windows::core::Error::empty)?;
        let pipeline = host.device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&signature),
            CS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: code.GetBufferPointer(),
                BytecodeLength: code.GetBufferSize(),
            },
            ..Default::default()
        })?;
        Ok((signature, pipeline))
    }
}

// CPU writers only touch immutable staging slices. Bindless readers can use an
// older range in any number of later flights, so no "first reader" timestamp
// grants permission to overwrite the live heap from the CPU.
fn ordered_requested() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("LARP_FED_ORDERED").is_some_and(|v| v == "1"))
}

pub(crate) fn ordered_active() -> bool {
    ORDERED.get().is_some()
}

pub(crate) fn packed_cuts() -> bool {
    ORDERED.get().is_some_and(|kernel| kernel.packed_cuts)
}

pub(crate) fn ordered_local() -> bool {
    static LOCAL: OnceLock<bool> = OnceLock::new();
    ordered_active() && *LOCAL.get_or_init(|| {
        std::env::var_os("LARP_FED_ORDERED_LOCAL").is_some_and(|v| v == "1")
    })
}

static ORDERED: OnceLock<Ordered> = OnceLock::new();
type Heap = (Vec<crate::heapfeed::Queued>, ID3D12Resource);

struct Commands {
    number: u64,
    buffer: ID3D12Resource,
    mapped: usize,
}

struct Ordered {
    packed_cuts: bool,
    packed: bool,
    signature: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    commands: Mutex<Vec<Commands>>,
}

impl Ordered {
    fn new(host: &Host) -> windows::core::Result<Self> {
        let packed_cuts = !cfg!(feature = "diagnostics") && !crate::heapfeed::prestage_enabled()
            && std::env::var_os("LARP_FED_PACKED_CUTS").is_some_and(|v| v == "1");
        let packed = packed_cuts || std::env::var_os("LARP_FED_ARENA_GROUPS").is_some_and(|v| v == "1");
        let (signature, pipeline) = make_pipeline(host, packed)?;
        tracing::info!(packed, packed_cuts, "ordered graphics heap source grouping");
        let mut commands = Vec::with_capacity(MAX_SLOTS);
        for _ in 0..MAX_SLOTS {
            let bytes = (MAX_COPIES * size_of::<Entry>()) as u64;
            let (buffer, mapped) = host.upload_buffer(Pool::FedHeap, bytes).ok_or_else(windows::core::Error::empty)?;
            commands.push(Commands { number: 0, buffer, mapped: mapped as usize });
        }
        Ok(Self { packed_cuts, packed, signature, pipeline, commands: Mutex::new(commands) })
    }

    /// No slot may serve both cuts of one submission, even if the first
    /// list has already been sent. A full ring just uses direct-list copies.
    fn reserve(&self, number: u64, len: usize) -> Option<(*mut Entry, u64)> {
        if !(MIN_COPIES..=MAX_COPIES).contains(&len) {
            return None;
        }
        let mut slots = self.commands.lock().unwrap_or_else(|e| e.into_inner());
        let finished = super::finished();
        let slot = slots.iter_mut().find(|s| s.number <= finished)?;
        slot.number = number;
        // SAFETY: the command buffer and its mapping live for the process.
        Some((slot.mapped as *mut Entry, unsafe { slot.buffer.GetGPUVirtualAddress() }))
    }
}

fn scatter_entry(offset: u64, at: u64, len: u64) -> Option<Entry> {
    if !(4..=MAX_REGION).contains(&len) || (offset | at | len) & 3 != 0
        || offset.checked_add(len)? > u64::from(u32::MAX)
        || at.checked_add(len)? > u64::from(u32::MAX)
    {
        return None;
    }
    Some(Entry { source: offset as u32, destination: at as u32, words: (len / 4) as u32 })
}

/// The planner separates conflicting writes into ordered runs. Inside one
/// run all destinations are disjoint, so group eligible writes by source
/// and keep irregular or large regions on CopyBufferRegion.
fn partition_run(
    run: &mut [usize],
    can_scatter: bool,
    key: impl Fn(usize) -> Option<usize>,
) -> usize {
    if !can_scatter || run.len() < MIN_COPIES {
        return 0;
    }
    run.sort_unstable_by_key(|&i| key(i).unwrap_or(usize::MAX));
    run.partition_point(|&i| key(i).is_some())
}

/// The input is already sorted by source, with no overlapping writes.
/// The command slot has space for one entry per input region. Unused
/// descriptors are bound to a live buffer so the table is always complete.
fn pack_sources(
    sorted: &[usize],
    source: impl Fn(usize) -> usize,
    mut write: impl FnMut(usize, usize, usize),
    mut dispatch: impl FnMut(&[usize], usize, usize),
) {
    let mut first = 0;
    let mut roots = [0; 8];
    let mut count = 0;
    let mut last = None;
    for (n, &i) in sorted.iter().enumerate() {
        let key = source(i);
        if last != Some(key) {
            if count == roots.len() {
                dispatch(&roots, first, n - first);
                first = n;
                count = 0;
            }
            roots[count] = i;
            count += 1;
            last = Some(key);
        }
        write(n, i, count - 1);
    }
    if count != 0 {
        dispatch(&roots[..count], first, sorted.len() - first);
    }
}

/// Both the early and final cuts of the heap go through this function.
/// Never fall back to a separate queue for an individual region or batch.
/// The submission lock orders these DIRECT lists with all previous readers
/// and writers. graphics_send waits for every live compute flight, and
/// sends_signal makes each upcoming compute flight wait for these lists.
pub(super) fn ordered_send(
    host: &Host,
    number: u64,
    heap: Option<Heap>,
    pending: Option<&mut Vec<Option<ID3D12CommandList>>>,
) -> Option<Heap> {
    let Some(kernel) = ORDERED.get() else { return heap };
    let (mut queued, buffer) = heap?;
    let zone = larp_tracy::zone!("graphics queue: record ordered fed-heap uploads");
    let packed = kernel.packed_cuts && {
        let plan = larp_tracy::zone!("fed heap: pack lane writes");
        let before = queued.len();
        let ok = crate::heapfeed::pack_lane_writes(&mut queued);
        plan.text(format_args!("in={before} out={} packed={ok}", queued.len()));
        ok
    };
    let mut runs = if packed || queued.windows(2).all(|p| {
        p[0].at.checked_add(p[0].len).is_some_and(|end| end <= p[1].at)
    }) {
        vec![(0..queued.len()).collect()]
    } else {
        super::copy_runs_core_with_order(queued.len(), |i| {
            (0, queued[i].at, queued[i].len)
        }, None, false).0
    };
    let commands = kernel.reserve(number, queued.len());
    let Some((lease, list)) = host.small_list() else {
        super::fail(format_args!("no graphics list for ordered fed-heap uploads"));
    };
    crate::cardzones::layer(&list, true, "layer: ordered fed-heap uploads");
    let entry = |i: usize| {
        let q = &queued[i];
        scatter_entry(q.offset, q.at, q.len)
    };
    let source = |i: usize| queued[i].buffer.as_raw() as usize;
    let mut scatter = 0usize;
    let mut copies = 0usize;
    let mut dispatches = 0usize;
    // SAFETY: all ranges are the original queued copies. The planner
    // preserves their final contents. The command slot has one writer,
    // index < queued.len() <= MAX_COPIES, and the staging arenas, dedicated
    // buffers and allocator remain live through this submission.
    let closed = unsafe {
        if let Some((_, address)) = commands {
            list.SetPipelineState(&kernel.pipeline);
            list.SetComputeRootSignature(&kernel.signature);
            list.SetComputeRootShaderResourceView(1, address);
            list.SetComputeRootUnorderedAccessView(3, buffer.GetGPUVirtualAddress());
        }
        for run in &mut runs {
            let split = partition_run(run, commands.is_some(), |i| entry(i).map(|_| source(i)));
            let (batched, regular) = run.split_at(split);
            if !batched.is_empty() && let Some((mapped, _)) = commands {
                list.ResourceBarrier(&[transition(&buffer, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
                if kernel.packed {
                    pack_sources(batched, source, |n, i, slot| {
                        let mut e = entry(i).unwrap();
                        e.words |= (slot as u32) << 16;
                        mapped.add(scatter + n).write(e);
                    }, |roots, first, count| {
                        let first_address = queued[roots[0]].buffer.GetGPUVirtualAddress();
                        list.SetComputeRootShaderResourceView(2, first_address);
                        for slot in 1..8 {
                            let address = roots.get(slot).map_or(first_address, |&i| queued[i].buffer.GetGPUVirtualAddress());
                            list.SetComputeRootShaderResourceView(3 + slot as u32, address);
                        }
                        list.SetComputeRoot32BitConstant(0, (scatter + first) as u32, 0);
                        list.Dispatch(count as u32, 1, 1);
                        dispatches += 1;
                    });
                    scatter += batched.len();
                } else {
                    for group in batched.chunk_by(|a, b| source(*a) == source(*b)) {
                        let first = scatter;
                        for &i in group {
                            mapped.add(scatter).write(entry(i).unwrap());
                            scatter += 1;
                        }
                        list.SetComputeRootShaderResourceView(2, queued[group[0]].buffer.GetGPUVirtualAddress());
                        list.SetComputeRoot32BitConstant(0, first as u32, 0);
                        list.Dispatch(group.len() as u32, 1, 1);
                        dispatches += 1;
                    }
                }
                list.ResourceBarrier(&[transition(&buffer, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON)]);
            }
            if !regular.is_empty() {
                list.ResourceBarrier(&[transition(&buffer, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_DEST)]);
                for &i in regular {
                    let q = &queued[i];
                    list.CopyBufferRegion(&buffer, q.at, &q.buffer, q.offset, q.len);
                }
                copies += regular.len();
                list.ResourceBarrier(&[transition(&buffer, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COMMON)]);
            }
        }
        crate::cardzones::layer_close(&list);
        list.Close().and_then(|_| list.cast::<ID3D12CommandList>())
    }.unwrap_or_else(|e| super::fail(format_args!("ordered fed-heap uploads failed ({e})")));
    zone.text(format_args!("input={} runs={} scatter={scatter} copies={copies} dispatches={dispatches}", queued.len(), runs.len()));
    super::keep_small(number, (lease, list), Vec::new());
    host.graphics_send(crate::queues::SEND_COPIES, |_| true);
    if let Some(batch) = pending {
        batch.push(Some(closed));
    } else {
        host.submit_uploads(&mut vec![Some(closed)]);
    }
    super::EarlyCopies { number, heap: Some((queued, buffer)), pieces: Vec::new() }.retire(true);
    None
}

#[cfg(test)]
mod ordered_tests {
    use super::*;

    #[test]
    fn only_exact_aligned_regions_use_shader_offsets() {
        let end = u64::from(u32::MAX) - 3;
        let entry = scatter_entry(16, end - 4096, 4096).unwrap();
        assert_eq!((entry.source, entry.destination as u64, entry.words), (16, end - 4096, 1024));
        for (off, at, len) in [
            (1, 0, 8), (0, 1, 8), (0, 0, 7), (0, 0, 0), (0, 0, 4100),
            (end, 0, 4), (0, end, 4), (u64::MAX - 3, 0, 8), (0, u64::MAX - 3, 8),
        ] {
            assert!(scatter_entry(off, at, len).is_none());
        }
    }

    #[test]
    fn ordered_mixed_dispatches_and_exact_copies_match_serial_bytes() {
        let mut state = 991u32;
        let mut next = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) as usize
        };
        let mut dst = vec![0u8; 65536];
        let mut expected = dst.clone();
        let mut scatter_count = 0;
        for batch in 0..1024 {
            let mut ops = Vec::new();
            for i in 0..256 {
                let source = next() % 8;
                let (offset, at, len) = match i {
                    0..=195 => (i * 160, i * 128, 4 * (1 + next() % 32)),
                    196..=206 => (3, i * 129, 7),
                    207 => (0, 28000, 4100),
                    208 => (0, 32768, 4096),
                    209 => (4, 0, 128),
                    _ => (next() % 1024, next() % 60000, 1 + next() % 512),
                };
                ops.push((source, offset, at, len));
            }
            let value = |s: usize, off: usize| (s * 179 + off * 71 + batch) as u8;
            for &(source, offset, at, len) in &ops {
                for j in 0..len {
                    expected[at + j] = value(source, offset + j);
                }
            }
            let mut runs = super::super::copy_runs_core_with_order(ops.len(), |i| {
                (0, ops[i].2 as u64, ops[i].3 as u64)
            }, None, false).0;
            for run in &mut runs {
                let item = |i: usize| {
                    let (_, offset, at, len) = ops[i];
                    scatter_entry(offset as u64, at as u64, len as u64)
                };
                let split = partition_run(run, batch % 3 != 0, |i| item(i).map(|_| ops[i].0));
                scatter_count += split;
                if batch % 3 == 0 { assert_eq!(split, 0); }
                let (batched, regular) = run.split_at(split);
                // In a dispatch different thread groups need no execution order.
                for &i in batched.iter().rev() {
                    let e = item(i).unwrap();
                    for lane in 0..64 {
                        for word in (lane..e.words).step_by(64) {
                            for byte in word * 4..word * 4 + 4 {
                                dst[(e.destination + byte) as usize] = value(ops[i].0, (e.source + byte) as usize);
                            }
                        }
                    }
                }
                for &i in regular {
                    let (s, off, at, len) = ops[i];
                    for j in 0..len {
                        dst[at + j] = value(s, off + j);
                    }
                }
            }
            assert_eq!(dst, expected, "batch {batch}");
        }
        assert!(scatter_count > 100_000);
    }
}
