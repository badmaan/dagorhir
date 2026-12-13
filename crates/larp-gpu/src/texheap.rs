//! Host textures for the textures the title places, cut from heaps that
//! stay.
//!
//! A committed texture is an allocation of the graphics kernel's on
//! Microsoft's runtime, and the title places textures by the thousand a
//! second while it streams. A texture placed in a heap that is there already
//! asks the kernel for nothing.
//!
//! The heaps and their pieces are D3D12 Memory Allocator's (`d3d12ma/`,
//! built by `build.rs`), behind the functions here: heaps of [`BLOCK`]
//! bytes in three pools (`[0]` 64 KiB non-RT/DS, `[1]` RT/DS, `[2]` 4 KiB
//! small non-RT/DS). A background worker (`larp-texheap-prealloc`) keeps
//! spare 64 MiB blocks pre-warmed ahead of streaming bursts and applies
//! `SetSpareBlocks` updates off the frame thread.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_BARRIER_LAYOUT, D3D12_CLEAR_VALUE, D3D12_RESOURCE_DESC, D3D12_RESOURCE_DESC1,
    D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
    D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    D3D12_RESOURCE_STATES, D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT, D3D12_TEXTURE_LAYOUT_UNKNOWN,
    ID3D12Device10, ID3D12Device12, ID3D12Heap, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter, IDXGIFactory4};
use windows::core::{GUID, HRESULT, IUnknown, Interface};

unsafe extern "C" {
    fn larp_d3d12ma_create(
        device: *mut c_void,
        adapter: *mut c_void,
        block: u64,
        defer_budget: i32,
        unlocked_growth: i32,
        heaps: *mut *mut c_void,
    ) -> HRESULT;
    fn larp_d3d12ma_texture(
        heaps: *mut c_void,
        device: *mut c_void,
        desc: *const D3D12_RESOURCE_DESC,
        state: i32,
        grow: i32,
        cache_sizes: i32,
        texture: *mut *mut c_void,
        bytes: *mut u64,
        how: *mut u32,
        saved: *mut u64,
        trace: Option<unsafe extern "C" fn(*mut c_void, u32)>,
        trace_data: *mut c_void,
    ) -> HRESULT;
    fn larp_d3d12ma_bytes(heaps: *mut c_void, all: *mut u64, taken: *mut u64, stats_only: i32);
    fn larp_d3d12ma_blocks(heaps: *mut c_void, count: *mut u64, bytes: *mut u64);
    fn larp_d3d12ma_alloc_piece(
        heaps: *mut c_void,
        size: u64,
        alignment: u64,
        on_small: i32,
        grow: i32,
        heap_out: *mut *mut c_void,
        offset_out: *mut u64,
        piece_out: *mut *mut c_void,
        how_out: *mut u32,
    ) -> HRESULT;
    fn larp_d3d12ma_spares(heaps: *mut c_void, count: u64);
    fn larp_d3d12ma_pool_free(heaps: *mut c_void, pool_idx: u32, free_bytes: *mut u64, empty_blocks: *mut u64);
    fn larp_d3d12ma_prealloc_one(heaps: *mut c_void, pool_idx: u32, target_empty: u32, direct: i32) -> u32;
}

/// Matches `PIECE` GUID in `d3d12ma/shim.cpp` for attaching a `D3D12MA::Allocation`
/// as private data on a `CreatePlacedResource2` texture.
const PIECE_GUID: GUID = GUID::from_values(
    0x5c2e_8e1b,
    0x93f4,
    0x4b0c,
    [0xa6, 0xd1, 0x3e, 0x7f, 0x0b, 0x2a, 0x9c, 0x44],
);

/// The size of a heap of the pools': textures of up to this are cut from
/// such heaps (the allocator's own default size for its heaps).
pub(crate) const BLOCK: u64 = 64 << 20;

const SMALL_MOST: u64 = 128 << 10;
const SMALL_ALIGNMENT: u64 = D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT as u64;

/// Minimum VRAM headroom (`4 GiB`) required for background `texheap` 64 MiB
/// block pre-allocation.
const TEXHEAP_PREALLOC_VRAM_MIN_HEADROOM: u64 = 4 << 30;
/// Free-byte low-water marks triggering background 64 MiB pre-warming in
/// `pools[0]` (default 64 KiB non-RT/DS: `192 MiB` = 3 blocks) and `pools[2]`
/// (4 KiB small non-RT/DS: `128 MiB` = 2 blocks).
const TEXHEAP_PREALLOC_LOW_WATER_POOL0: u64 = 3 * BLOCK;
const TEXHEAP_PREALLOC_LOW_WATER_POOL2: u64 = 2 * BLOCK;
/// Target spare empty 64 MiB blocks maintained ahead of streaming demand.
const TEXHEAP_PREALLOC_TARGET_POOL0: u32 = 3;
const TEXHEAP_PREALLOC_TARGET_POOL2: u32 = 2;
/// With [`TEXHEAP_PREALLOC_ROOMY`] of the card's budget free, the targets
/// and low-water marks are these many blocks: a burst at speed placed more
/// than three blocks of textures between two looks of the worker, and the
/// heap the storage worker then made itself stood on the frame's path (a
/// device wait of 1 to 3 ms in the longest frames).
const TEXHEAP_PREALLOC_ROOMY_POOL0: u32 = 8;
const TEXHEAP_PREALLOC_ROOMY_POOL2: u32 = 4;
const TEXHEAP_PREALLOC_ROOMY: u64 = 8 << 30;

/// The pools' spare-block targets now: roomy ones where the card has room.
fn texheap_prealloc_targets() -> (u32, u32) {
    match crate::cardmem::figures() {
        Some(f) if f.budget.saturating_sub(f.used) >= TEXHEAP_PREALLOC_ROOMY => {
            (TEXHEAP_PREALLOC_ROOMY_POOL0, TEXHEAP_PREALLOC_ROOMY_POOL2)
        }
        _ => (TEXHEAP_PREALLOC_TARGET_POOL0, TEXHEAP_PREALLOC_TARGET_POOL2),
    }
}

const TEXHEAP_WORK_SPARES: u8 = 1 << 0;
const TEXHEAP_WORK_POOL0: u8 = 1 << 1;
const TEXHEAP_WORK_POOL2: u8 = 1 << 2;

/// The allocator and its pools (the shim's `Heaps`), kept for the run.
struct Allocator(*mut c_void);
// SAFETY: D3D12 Memory Allocator's allocator is made for use from any
// thread (its own locks).
unsafe impl Send for Allocator {}
// SAFETY: as above.
unsafe impl Sync for Allocator {}

static ALLOCATOR: OnceLock<Option<Allocator>> = OnceLock::new();
static SPARES: AtomicU64 = AtomicU64::new(crate::cardmem::SPARES_TIGHT as u64);
static PREALLOC_NUDGE_OPS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn trace_texture_placement() -> bool {
    static TRACE: OnceLock<bool> = OnceLock::new();
    larp_tracy::connected() && *TRACE.get_or_init(|| std::env::var_os("LARP_TRACY_TEXHEAP").is_some_and(|v| v == "1"))
}

/// Pure headroom gate deciding whether background `texheap` 64 MiB block
/// pre-allocation is permitted given VRAM figures and commit pressure.
#[inline]
pub(crate) fn texheap_prealloc_headroom_ok(
    vram: Option<crate::cardmem::Figures>,
    commit_pressured: bool,
) -> bool {
    if commit_pressured {
        return false;
    }
    let Some(f) = vram else {
        return false;
    };
    f.used < f.target() && f.budget.saturating_sub(f.used) >= TEXHEAP_PREALLOC_VRAM_MIN_HEADROOM
}

/// Computes the effective spare-block prealloc target for `pool_idx` (`0` or `2`),
/// capped by the currently configured `spares` limit so D3D12MA never destroys
/// a freshly pre-warmed block on release.
#[inline]
const fn texheap_prealloc_target_spares(pool_idx: u32, current_spares: u64, targets: (u32, u32)) -> u32 {
    let want = match pool_idx {
        0 => targets.0 as u64,
        2 => targets.1 as u64,
        _ => 0,
    };
    if current_spares < want {
        current_spares as u32
    } else {
        want as u32
    }
}

struct TexheapWorkerSignal {
    pending_mask: Mutex<u8>,
    cvar: Condvar,
}

static TEXHEAP_WORKER: OnceLock<Option<TexheapWorkerSignal>> = OnceLock::new();

fn texheap_worker_signal() -> Option<&'static TexheapWorkerSignal> {
    TEXHEAP_WORKER
        .get_or_init(|| {
            let spawned = std::thread::Builder::new()
                .name("larp-texheap-prealloc".into())
                .spawn(texheap_worker_loop);
            match spawned {
                Ok(_) => Some(TexheapWorkerSignal {
                    pending_mask: Mutex::new(0),
                    cvar: Condvar::new(),
                }),
                Err(e) => {
                    tracing::warn!(error = %e, "texheap: failed to spawn larp-texheap-prealloc worker");
                    None
                }
            }
        })
        .as_ref()
}

#[inline]
fn nudge_texheap_worker(bits: u8) -> bool {
    let Some(sig) = texheap_worker_signal() else {
        return false;
    };
    let mut mask = sig.pending_mask.lock().unwrap_or_else(|e| e.into_inner());
    if (*mask & bits) != bits {
        *mask |= bits;
        sig.cvar.notify_one();
    }
    true
}

fn texheap_worker_loop() {
    #[cfg(target_os = "windows")]
    // SAFETY: lowers priority of our dedicated background prealloc/shrink thread
    // so it never preempts render, submission, or DStorage threads.
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
        };
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }

    let sig = loop {
        if let Some(Some(sig)) = TEXHEAP_WORKER.get() {
            break sig;
        }
        std::thread::yield_now();
    };

    let mut applied_spares: u64 = u64::MAX;
    let direct = std::env::var_os("LARP_TEX_DIRECT_PREWARM").is_some_and(|v| v == "1");
    tracing::info!(direct, "texheap: prewarm texture heaps outside the pool lock");

    loop {
        let mask = {
            let mut m = sig.pending_mask.lock().unwrap_or_else(|e| e.into_inner());
            while *m == 0 {
                m = sig.cvar.wait(m).unwrap_or_else(|e| e.into_inner());
            }
            let taken = *m;
            *m = 0;
            taken
        };

        let Some(allocator) = ALLOCATOR.get().and_then(Option::as_ref) else {
            continue;
        };

        // Always apply pending `SetSpareBlocks` updates first so D3D12MA's
        // `m_SpareBlocks` is strictly up-to-date before any pre-allocation.
        let spares = SPARES.load(Ordering::Acquire);
        if (mask & TEXHEAP_WORK_SPARES) != 0 || spares != applied_spares {
            // SAFETY: allocator is live for the run; `SetSpareBlocks` is mutex-protected
            // and destroys excess heaps outside the pool mutex.
            unsafe { larp_d3d12ma_spares(allocator.0, spares) };
            applied_spares = spares;
        }

        if !crate::heaps::alloc_stall_v2_opt_enabled() || !crate::heaps::alloc_prewarm_opt_enabled() {
            continue;
        }

        let targets = texheap_prealloc_targets();
        let roomy = targets.0 > TEXHEAP_PREALLOC_TARGET_POOL0;
        for &(bit, pool_idx, low_water, max_iters) in &[
            (
                TEXHEAP_WORK_POOL0,
                0u32,
                if roomy { u64::from(targets.0) * BLOCK } else { TEXHEAP_PREALLOC_LOW_WATER_POOL0 },
                targets.0,
            ),
            (
                TEXHEAP_WORK_POOL2,
                2u32,
                if roomy { u64::from(targets.1) * BLOCK } else { TEXHEAP_PREALLOC_LOW_WATER_POOL2 },
                targets.1,
            ),
        ] {
            if (mask & bit) == 0 {
                continue;
            }
            for iter in 0..max_iters {
                let (_, commit_pressured) = crate::heaps::host_mem_telemetry();
                if !crate::heaps::alloc_stall_v2_opt_enabled()
                    || !crate::heaps::alloc_prewarm_opt_enabled()
                    || !texheap_prealloc_headroom_ok(crate::cardmem::figures(), commit_pressured)
                    || !crate::cardmem::may_grow(BLOCK)
                {
                    break;
                }
                let spares = SPARES.load(Ordering::Acquire);
                if spares != applied_spares {
                    // SAFETY: allocator is live for the run.
                    unsafe { larp_d3d12ma_spares(allocator.0, spares) };
                    applied_spares = spares;
                }
                let target = texheap_prealloc_target_spares(pool_idx, spares, targets);
                if target == 0 || iter >= target {
                    break;
                }
                let (mut free_bytes, mut empty_blocks) = (0u64, 0u64);
                // SAFETY: allocator is live for the run; out pointers are valid.
                unsafe {
                    larp_d3d12ma_pool_free(allocator.0, pool_idx, &mut free_bytes, &mut empty_blocks);
                }
                if free_bytes >= low_water || empty_blocks >= u64::from(target) {
                    break;
                }
                // SAFETY: allocator is live; `larp_d3d12ma_prealloc_one` is thread-safe.
                let _zone = larp_tracy::zone!("texheap: prewarm an empty texture heap");
                let made = unsafe { larp_d3d12ma_prealloc_one(allocator.0, pool_idx, target, direct.into()) };
                if made == 0 {
                    break;
                }
            }
        }
    }
}

#[inline]
fn maybe_nudge_pool_prealloc(on_small: bool, force: bool) {
    if !crate::heaps::alloc_stall_v2_opt_enabled() || !crate::heaps::alloc_prewarm_opt_enabled() {
        return;
    }
    if !force && (PREALLOC_NUDGE_OPS.fetch_add(1, Ordering::Relaxed) & 31) != 0 {
        return;
    }
    let (_, commit_pressured) = crate::heaps::host_mem_telemetry();
    if !texheap_prealloc_headroom_ok(crate::cardmem::figures(), commit_pressured) {
        return;
    }
    let bit = if on_small { TEXHEAP_WORK_POOL2 } else { TEXHEAP_WORK_POOL0 };
    let _ = nudge_texheap_worker(bit);
}

fn allocator(host: &crate::host::Host) -> Option<&'static Allocator> {
    ALLOCATOR
        .get_or_init(|| {
            let defer_budget = std::env::var_os("LARP_TEX_DEFER_ALLOC_BUDGET").is_some_and(|v| v == "1");
            let unlocked_growth = std::env::var_os("LARP_TEX_UNLOCKED_GROWTH").is_some_and(|v| v == "1");
            // SAFETY: plain queries and object creation; the allocator
            // holds the device and the adapter it is given.
            let made = unsafe {
                (|| -> windows::core::Result<Allocator> {
                    let adapter: IDXGIAdapter = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))?
                        .EnumAdapterByLuid(host.device.GetAdapterLuid())?;
                    let mut allocator = std::ptr::null_mut();
                    larp_d3d12ma_create(
                        host.device.as_raw(),
                        adapter.as_raw(),
                        BLOCK,
                        defer_budget.into(),
                        unlocked_growth.into(),
                        &mut allocator,
                    )
                    .ok()?;
                    let spares = SPARES.load(Ordering::Acquire);
                    larp_d3d12ma_spares(allocator, spares);
                    Ok(Allocator(allocator))
                })()
            };
            match made {
                Ok(allocator) => {
                    tracing::info!(
                        defer_budget,
                        unlocked_growth,
                        "placed textures: host textures cut from D3D12 Memory Allocator's heaps of {} MB in the \
                         layer's pools, a heap made while the card's budget allows",
                        BLOCK >> 20
                    );
                    Some(allocator)
                }
                Err(e) => {
                    tracing::error!(error = %e, "placed textures: no allocator for their host textures: none is made");
                    None
                }
            }
        })
        .as_ref()
}

#[inline]
fn small_4k_eligible(desc: &D3D12_RESOURCE_DESC, whole_size: u64) -> bool {
    whole_size <= SMALL_MOST
        && desc.Alignment == 0
        && desc.SampleDesc.Count == 1
        && desc.Layout == D3D12_TEXTURE_LAYOUT_UNKNOWN
        && desc.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER
        && (desc.Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)).0 == 0
}

/// Whether a title texture (`resource::host_texture`) is structurally eligible
/// for `texheap`'s non-RT/DS 64 MiB D3D12MA pools.
#[inline]
pub(crate) fn desc1_eligible(desc: &D3D12_RESOURCE_DESC) -> bool {
    desc.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER
        && desc.SampleDesc.Count == 1
        && desc.Layout == D3D12_TEXTURE_LAYOUT_UNKNOWN
        && (desc.Flags
            & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL
                | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS))
            .0
            == 0
}

/// Eligibility for a recycled piece sized by the original allocation query.
/// Every subresource must be written before a GPU read because pieces can
/// contain prior allocations' data. Castable resources require the separate
/// query in [`texture_desc1`] to account for the full format list.
#[inline]
pub(crate) fn desc1_pool_eligible(
    desc: &D3D12_RESOURCE_DESC,
    castable_formats_len: usize,
    full_init_guaranteed: bool,
) -> bool {
    full_init_guaranteed && castable_formats_len == 0 && desc1_eligible(desc)
}

/// A fully uploaded castable texture can also use the non-RT/DS pool when
/// the driver can size it with its complete castable-format list.
pub(crate) fn desc1_pool_candidate(
    desc: &D3D12_RESOURCE_DESC,
    castable_formats_len: usize,
    full_init: bool,
) -> bool {
    if castable_formats_len == 0 {
        return desc1_pool_eligible(desc, castable_formats_len, full_init);
    }
    if !full_init || !desc1_eligible(desc) {
        return false;
    }
    static CASTABLE: OnceLock<bool> = OnceLock::new();
    *CASTABLE.get_or_init(|| {
        let on = std::env::var_os("LARP_TEX_POOL_CASTABLE").is_some_and(|v| v == "1");
        tracing::info!(on, "placed textures: pool fully initialized castable textures");
        on
    })
}

/// Allocation requirements for an uncast texture on the host device, node
/// mask 0. Retain the complete result for exact descriptions, including
/// the separately queried 4 KiB alignment variant.
pub(crate) fn allocation_info(
    host: &crate::host::Host,
    desc: D3D12_RESOURCE_DESC,
) -> windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_ALLOCATION_INFO {
    use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_ALLOCATION_INFO;
    let query = || {
        let _zone = larp_tracy::zone!("texture: query host allocation size");
        // SAFETY: plain device query on a live device.
        unsafe { host.device.GetResourceAllocationInfo(0, &[desc]) }
    };
    if !cache_texture_sizes() {
        return query();
    }
    type TextureSize = (D3D12_RESOURCE_DESC, D3D12_RESOURCE_ALLOCATION_INFO);
    thread_local! {
        static SIZES: std::cell::RefCell<Vec<TextureSize>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    if let Some(info) = SIZES.with(|sizes| {
        sizes.borrow().iter().rev().find(|(key, _)| *key == desc).map(|&(_, info)| info)
    }) {
        return info;
    }
    let info = query();
    if info.SizeInBytes != 0 && info.SizeInBytes != u64::MAX && info.Alignment != 0 {
        SIZES.with(|sizes| {
            let mut sizes = sizes.borrow_mut();
            if sizes.len() == 32 {
                sizes.remove(0);
            }
            sizes.push((desc, info));
        });
    }
    info
}

/// Places an eligible non-RT/DS title texture in `texheap`'s pre-warmed D3D12MA
/// pools via `ID3D12Device10::CreatePlacedResource2`, preserving enhanced-barrier
/// `layout` and `clear_value`.
///
/// Returns `None` when disabled, ineligible, a castable allocation cannot be sized,
/// or not guaranteed to be fully initialized before read (`!full_init_guaranteed`),
/// larger than [`BLOCK`] (`64 MiB`), or if placement fails, so the caller falls
/// back cleanly to `CreateCommittedResource3`.
#[track_caller]
#[allow(clippy::too_many_arguments)]
pub(crate) fn texture_desc1(
    host: &crate::host::Host,
    device10: &ID3D12Device10,
    plain: &D3D12_RESOURCE_DESC,
    desc1: &D3D12_RESOURCE_DESC1,
    layout: D3D12_BARRIER_LAYOUT,
    clear_value: Option<*const D3D12_CLEAR_VALUE>,
    castable_formats: &[DXGI_FORMAT],
    full_init_guaranteed: bool,
) -> Option<(ID3D12Resource, u64)> {
    if !crate::heaps::alloc_prewarm_opt_enabled()
        || !desc1_pool_candidate(plain, castable_formats.len(), full_init_guaranteed)
    {
        return None;
    }
    let allocator = allocator(host)?;
    let casts = (!castable_formats.is_empty()).then_some(castable_formats);
    let whole = if let Some(formats) = casts {
        let device12 = device10.cast::<ID3D12Device12>().ok()?;
        let count = u32::try_from(formats.len()).ok()?;
        let list = formats.as_ptr();
        // SAFETY: one resource description and one live list with `count` formats.
        unsafe { device12.GetResourceAllocationInfo3(0, 1, desc1, Some(&count), Some(&list), None) }
    } else {
        allocation_info(host, *plain)
    };
    if whole.SizeInBytes == u64::MAX || whole.Alignment == 0 || whole.SizeInBytes > BLOCK {
        return None;
    }
    let trace = trace_texture_placement();
    let grow = {
        let _zone = trace.then(|| larp_tracy::zone!("texheap: check desc1 placement budget"));
        crate::cardmem::may_grow(BLOCK)
    };

    let try_place = |size: u64, align: u64, on_small: bool, d1: &D3D12_RESOURCE_DESC1| -> Option<(ID3D12Resource, u32)> {
        let mut heap_raw = std::ptr::null_mut();
        let mut offset = 0u64;
        let mut piece_raw = std::ptr::null_mut();
        let mut how = 0u32;
        let allocate = trace.then(|| larp_tracy::zone!("texheap: allocate desc1 heap piece", "bytes={size} alignment={align}"));
        // SAFETY: allocator is live; out pointers are valid.
        let hr = unsafe {
            larp_d3d12ma_alloc_piece(
                allocator.0,
                size,
                align,
                i32::from(on_small),
                i32::from(grow),
                &mut heap_raw,
                &mut offset,
                &mut piece_raw,
                &mut how,
            )
        };
        drop(allocate);
        if hr.is_err() || heap_raw.is_null() || piece_raw.is_null() {
            return None;
        }
        // SAFETY: `piece_raw` is a fresh owned `IUnknown*` (`D3D12MA::Allocation*`).
        let piece_unknown = unsafe { IUnknown::from_raw(piece_raw) };
        // SAFETY: `heap_raw` is borrowed from `piece_unknown` (alive for this scope);
        // `ManuallyDrop` ensures we never call `Release` on the borrowed pointer.
        let heap_borrowed = std::mem::ManuallyDrop::new(unsafe { ID3D12Heap::from_raw(heap_raw) });
        let mut texture: Option<ID3D12Resource> = None;
        let create = trace.then(|| larp_tracy::zone!("texheap: native CreatePlacedResource2", "bytes={size} alignment={align}"));
        // SAFETY: live heap from D3D12MA at `offset` matching `(size, align)`.
        let made = unsafe {
            device10.CreatePlacedResource2(
                &*heap_borrowed,
                offset,
                d1,
                layout,
                clear_value,
                casts,
                &mut texture,
            )
        };
        drop(create);
        let texture = made.ok().and(texture)?;
        let _attach = trace.then(|| larp_tracy::zone!("texheap: attach desc1 heap piece"));
        // SAFETY: attaches `piece_unknown` so D3D12MA reclaims the piece when `texture` dies.
        if unsafe { texture.SetPrivateDataInterface(&PIECE_GUID, &piece_unknown) }.is_err() {
            return None;
        }
        Some((texture, how))
    };

    let (texture, bytes, how, saved) = if casts.is_none() && small_4k_eligible(plain, whole.SizeInBytes) {
        let mut d4k = *plain;
        d4k.Alignment = SMALL_ALIGNMENT;
        let s = allocation_info(host, d4k);
        if s.SizeInBytes != u64::MAX && s.Alignment == SMALL_ALIGNMENT && s.SizeInBytes < whole.SizeInBytes {
            let mut d1_4k = *desc1;
            d1_4k.Alignment = SMALL_ALIGNMENT;
            if let Some((t, how)) = try_place(s.SizeInBytes, s.Alignment, true, &d1_4k) {
                (t, s.SizeInBytes, how | 4, whole.SizeInBytes - s.SizeInBytes)
            } else {
                let (t, how) = try_place(whole.SizeInBytes, whole.Alignment, false, desc1)?;
                (t, whole.SizeInBytes, how, 0)
            }
        } else {
            let (t, how) = try_place(whole.SizeInBytes, whole.Alignment, false, desc1)?;
            (t, whole.SizeInBytes, how, 0)
        }
    } else {
        let (t, how) = try_place(whole.SizeInBytes, whole.Alignment, false, desc1)?;
        (t, whole.SizeInBytes, how, 0)
    };

    match how & 3 {
        1 => crate::cardmem::add(crate::cardmem::PAST_TARGET, 1),
        2 => crate::cardmem::add(crate::cardmem::OWN_HEAP, 1),
        _ => {}
    }
    crate::cardmem::add(crate::cardmem::PLACED, 1);
    if how & 4 != 0 {
        crate::cardmem::add(crate::cardmem::PLACED_SMALL, 1);
        crate::cardmem::add(crate::cardmem::PLACED_SMALL_SAVED, saved);
    }
    crate::made::at("title texture placed in texheap", bytes);
    if grow && (how & 3) != 2 {
        maybe_nudge_pool_prealloc((how & 4) != 0, (how & 3) != 0);
    }
    Some((texture, bytes))
}

pub(crate) fn cache_texture_sizes() -> bool {
    static CACHE_SIZES: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&CACHE_SIZES, "LARP_TEX_SIZE_ONCE", "cache placed texture allocation sizes")
}

// The shim advances this stack-owned zone on the calling thread and retains no pointer.
unsafe extern "C" fn texture_phase(data: *mut c_void, phase: u32) {
    // SAFETY: texture passes its own live zone as the callback context.
    let zone = unsafe { &mut *data.cast::<larp_tracy::Zone>() };
    *zone = larp_tracy::Zone::off();
    *zone = match phase {
        1 => larp_tracy::zone!("texheap: query placed texture size"),
        2 => larp_tracy::zone!("texheap: allocate placed texture piece"),
        3 => larp_tracy::zone!("texheap: CreatePlacedResource"),
        4 => larp_tracy::zone!("texheap: attach placed texture piece"),
        _ => larp_tracy::Zone::off(),
    };
}

/// A host texture of `desc` (the host's layout) in `state`, placed in a
/// piece of a heap of the allocator's (module comment: whether one may be
/// made for it). `None`, said once, if the allocator or the host refuses
/// it.
#[track_caller]
pub(crate) fn texture(
    host: &crate::host::Host,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<(ID3D12Resource, u64)> {
    let allocator = allocator(host)?;
    let mut texture = std::ptr::null_mut();
    let (mut bytes, mut how, mut saved) = (0u64, 0u32, 0u64);
    let tracing_placement = trace_texture_placement();
    let grow = {
        let _zone = if tracing_placement {
            larp_tracy::zone!("texheap: check placed texture budget")
        } else {
            larp_tracy::Zone::off()
        };
        crate::cardmem::may_grow(BLOCK)
    };
    let mut phase = larp_tracy::Zone::off();
    let trace = tracing_placement.then_some(texture_phase as unsafe extern "C" fn(_, _));
    // SAFETY: the allocator and the device are live; `desc` is a whole
    // description the caller holds; the out pointers are ours.
    let made = unsafe {
        larp_d3d12ma_texture(
            allocator.0,
            host.device.as_raw(),
            desc,
            state.0,
            grow.into(),
            cache_texture_sizes().into(),
            &mut texture,
            &mut bytes,
            &mut how,
            &mut saved,
            trace,
            (&raw mut phase).cast(),
        )
    };
    if made.is_err() || texture.is_null() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::error!(
                error = %windows::core::Error::from(made),
                bytes,
                "placed textures: a host texture could not be placed in a heap: none is made (said once)"
            );
        });
        return None;
    }
    match how & 3 {
        1 => crate::cardmem::add(crate::cardmem::PAST_TARGET, 1),
        2 => crate::cardmem::add(crate::cardmem::OWN_HEAP, 1),
        _ => {}
    }
    crate::cardmem::add(crate::cardmem::PLACED, 1);
    if how & 4 != 0 {
        crate::cardmem::add(crate::cardmem::PLACED_SMALL, 1);
        crate::cardmem::add(crate::cardmem::PLACED_SMALL_SAVED, saved);
    }
    crate::made::at("texture placed in a heap", bytes);
    if grow && (how & 3) != 2 {
        // SAFETY: `desc` is a valid description pointer from our caller.
        let is_target = unsafe {
            ((*desc).Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)).0 != 0
        };
        if !is_target {
            maybe_nudge_pool_prealloc((how & 4) != 0, (how & 3) != 0);
        }
    }
    // SAFETY: a reference the call gave us.
    Some((unsafe { ID3D12Resource::from_raw(texture) }, bytes))
}

/// The bytes of the heaps on the card and, of them, those in pieces taken
/// (the allocator's own counts); `None` before the first texture.
pub(crate) fn bytes() -> Option<[u64; 2]> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    static STATS_ONLY: OnceLock<bool> = OnceLock::new();
    let stats_only = *STATS_ONLY.get_or_init(|| {
        let on = std::env::var_os("LARP_TEX_STATS_ONLY").is_some_and(|v| v == "1");
        tracing::info!(on, "texheap: read allocation statistics without refreshing the allocator budget");
        on
    });
    let (mut heaps, mut taken) = (0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe { larp_d3d12ma_bytes(allocator.0, &mut heaps, &mut taken, stats_only.into()) };
    Some([heaps, taken])
}

/// The pools' heaps, their count and bytes, and the bytes of all the
/// allocator's heaps (the rest are heaps of one texture); `None` before
/// the first texture. A pass over the heaps: for a line, not a frame.
pub(crate) fn blocks() -> Option<[u64; 3]> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut count, mut pooled) = (0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe { larp_d3d12ma_blocks(allocator.0, &mut count, &mut pooled) };
    let [all, _] = bytes()?;
    Some([count, pooled, all])
}

/// Updates how many empty 64 MiB blocks each pool keeps (`crate::cardmem::spare_blocks`).
/// Offloaded to `larp-texheap-prealloc` when `LARP_ALLOC_STALL_V2_OPT` is enabled.
pub(crate) fn keep_spares(count: usize) {
    if SPARES.swap(count as u64, Ordering::AcqRel) == count as u64 {
        return;
    }
    let Some(allocator) = ALLOCATOR.get().and_then(Option::as_ref) else { return };
    if crate::heaps::alloc_stall_v2_opt_enabled() && nudge_texheap_worker(TEXHEAP_WORK_SPARES) {
        return;
    }
    // SAFETY: the allocator is live for the run.
    unsafe { larp_d3d12ma_spares(allocator.0, count as u64) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_NONE};
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};

    fn sample_tex_desc() -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: 256,
            Height: 256,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
        }
    }

    #[test]
    fn desc1_pool_eligibility_rejects_castable_rt_ds_uav_and_unzeroed_contracts() {
        let mut d = sample_tex_desc();
        assert!(desc1_pool_eligible(&d, 0, true));
        assert!(!desc1_pool_eligible(&d, 1, true));
        assert!(!desc1_pool_eligible(&d, 0, false));
        assert!(!desc1_pool_eligible(&d, 2, false));

        d.Flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        assert!(!desc1_pool_eligible(&d, 0, true));
        d.Flags = D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
        assert!(!desc1_pool_eligible(&d, 0, true));
        d.Flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        assert!(!desc1_pool_eligible(&d, 0, true));
    }

    #[test]
    fn texheap_prealloc_headroom_and_spare_target_gating() {
        let ok_vram = Some(crate::cardmem::Figures {
            budget: 32 << 30,
            system: 32 << 30,
            used: 12 << 30,
        });
        assert!(texheap_prealloc_headroom_ok(ok_vram, false));
        assert!(!texheap_prealloc_headroom_ok(ok_vram, true));
        assert!(!texheap_prealloc_headroom_ok(None, false));

        let tight_vram = Some(crate::cardmem::Figures {
            budget: 16 << 30,
            system: 16 << 30,
            used: (12 << 30) + 1,
        });
        assert!(!texheap_prealloc_headroom_ok(tight_vram, false));

        assert_eq!(texheap_prealloc_target_spares(0, crate::cardmem::SPARES_ROOM as u64, (TEXHEAP_PREALLOC_TARGET_POOL0, TEXHEAP_PREALLOC_TARGET_POOL2)), 3);
        assert_eq!(texheap_prealloc_target_spares(2, crate::cardmem::SPARES_ROOM as u64, (TEXHEAP_PREALLOC_TARGET_POOL0, TEXHEAP_PREALLOC_TARGET_POOL2)), 2);
        assert_eq!(texheap_prealloc_target_spares(0, crate::cardmem::SPARES_TIGHT as u64, (TEXHEAP_PREALLOC_TARGET_POOL0, TEXHEAP_PREALLOC_TARGET_POOL2)), 2);
        assert_eq!(texheap_prealloc_target_spares(1, crate::cardmem::SPARES_ROOM as u64, (TEXHEAP_PREALLOC_TARGET_POOL0, TEXHEAP_PREALLOC_TARGET_POOL2)), 0);
    }
}
