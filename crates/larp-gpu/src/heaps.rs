//! Host buffers cut from heaps of ours, for the buffers a frame makes and
//! lets go.
//!
//! A committed buffer is an allocation of the graphics kernel's on
//! Microsoft's runtime (`crate::made`): made and freed every frame by the
//! hundred, they keep the card at paging work. A placed buffer is a piece of
//! a heap that stays: making one maps nothing, and letting it go gives its
//! piece back for the next. vkd3d-proton cuts its buffers so by itself.
//!
//! A piece is whole multiples of 64 KiB, the alignment D3D12 places a
//! buffer on; it is given back when the host destroys the buffer, by a
//! private-data object of the buffer's that the host releases then (as
//! `crate::host`'s `Gone`). The layer lets a buffer go only once the
//! submissions that name it have finished (`crate::host::retire`, a list's
//! reset), so a piece is never taken again while the card may use it.
//!
//! What a piece holds when it is taken again is what the buffer before it
//! held: a committed buffer starts zeroed, a placed one does not. So only
//! buffers whose taker writes every byte it reads later are cut from the
//! dirty scratch pools (`buffer`, `tiles`), or callers explicitly zero the
//! mapped bytes (`card_mapped_buffer`, `shared_buffer`). Device-local zero-
//! initialized UAV buffers (`uav_buffer_zeroed`) carve strictly from the
//! monotonic untouched virgin tail `[virgin_at..HEAP)` of freshly created
//! D3D12-zeroed heaps (created without `D3D12_HEAP_FLAG_CREATE_NOT_ZEROED`).
//!
//! **Heaps go back.** A piece is taken from the fullest heap that has room
//! for it, so that pieces gather in few heaps and the others empty. Empty
//! heaps beyond `spare_empty_heaps_for` are either recycled directly into
//! `PREWARM_RESERVE` (with zero D3D12 `Release`/`CreateHeap`) or dropped
//! off-thread via `crate::host::reap_now` (`larp-reaper`).
//!
//! **The lock.** `POOLS` protects the per-kind tables of heaps and their
//! free pieces. `CreateHeap` runs outside `POOLS` (serialized per kind by
//! `CREATE_LOCK`), and background pre-warming (`larp-heap-prealloc`) keeps
//! warm reserves ready ahead of burst allocations.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

/// A heap's size, and the largest buffer cut from one (larger ones are
/// committed, as before). Under `LARP_ALLOC_STALL_V2_OPT` (default ON), `MOST`
/// is raised from 32 MiB to 64 MiB (exact half of a 128 MiB heap, 64 KiB aligned).
const HEAP: u64 = 128 << 20;
const MOST_LEGACY: u64 = 32 << 20;
const MOST: u64 = 64 << 20;
/// What a buffer is placed on (`D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT`).
const STEP: u64 = 64 << 10;

const KINDS: usize = 5;

#[inline]
pub(crate) const fn effective_most(v2_opt: bool) -> u64 {
    if v2_opt { MOST } else { MOST_LEGACY }
}


/// Whether background heap pre-warming, placed `card_mapped` suballocation,
/// and `texheap` `CreatePlacedResource2` routing are enabled
/// (`LARP_ALLOC_PREWARM_OPT`, default ON; set `0`/`false`/`off`/`no` to disable).
#[inline]
pub(crate) const fn alloc_prewarm_opt_enabled() -> bool {
    true
}

/// Whether the v2 allocation-stall optimizations are enabled
/// (`LARP_ALLOC_STALL_V2_OPT`, default ON; set `0`/`false`/`off`/`no` to disable).
#[inline]
pub(crate) const fn alloc_stall_v2_opt_enabled() -> bool {
    true
}

/// Whether empty-heap anti-thrash retention, per-place headroom gating,
/// normal-priority pre-warm replenishment, and larger warm reserves are enabled
/// (`LARP_HEAPS_THRASH_OPT`, default ON; set `0`/`false`/`off`/`no` to disable).
#[inline]
pub(crate) const fn heaps_thrash_opt_enabled() -> bool {
    true
}

/// Whether zero-initialized placed UAV suballocation from pre-warmed `DEFAULT`
/// heaps (`uav_buffer_zeroed`) and overwrite-before-read `uav_buffer_scratch`
/// routing are enabled (`LARP_UAV_POOL_OPT`, default ON; set
/// `0`/`false`/`off`/`no` to disable cleanly).
#[inline]
pub(crate) const fn uav_pool_opt_enabled() -> bool {
    true
}

/// Where a buffer's memory is and how it is reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Kind {
    /// The card's memory; shaders may write it.
    Card = 0,
    /// Upload memory, mapped for writing.
    Upload = 1,
    /// Read-back memory.
    ReadBack = 2,
    /// System memory the CPU maps (write-back) and shaders read and write
    /// (`Host::shared_buffer`'s).
    Shared = 3,
    /// ReBAR CPU-mapped device-local memory (`D3D12_HEAP_TYPE_GPU_UPLOAD`,
    /// `Host::card_mapped_buffer`'s).
    GpuUpload = 4,
}

impl Kind {
    /// Where its heaps lie, for `crate::hostmem`.
    fn place(self) -> crate::hostmem::Place {
        if matches!(self, Kind::Card | Kind::GpuUpload) {
            crate::hostmem::Place::Card
        } else {
            crate::hostmem::Place::Pc
        }
    }
}

fn kind_from_index(idx: usize) -> Option<Kind> {
    match idx {
        0 => Some(Kind::Card),
        1 => Some(Kind::Upload),
        2 => Some(Kind::ReadBack),
        3 => Some(Kind::Shared),
        4 => Some(Kind::GpuUpload),
        _ => None,
    }
}

pub(crate) fn gpu_upload_supported(device: &ID3D12Device) -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
        // SAFETY: plain query into a struct of its size.
        let asked = unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS16,
                (&raw mut options).cast(),
                size_of_val(&options) as u32,
            )
        };
        asked.is_ok() && options.GPUUploadHeapSupported.as_bool()
    })
}

fn heap_properties(kind: Kind) -> D3D12_HEAP_PROPERTIES {
    match kind {
        Kind::Card => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
        Kind::Upload => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() },
        Kind::ReadBack => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
        Kind::Shared => D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_CUSTOM,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
            MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
            ..Default::default()
        },
        Kind::GpuUpload => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_GPU_UPLOAD, ..Default::default() },
    }
}

fn heap_desc(kind: Kind) -> D3D12_HEAP_DESC {
    D3D12_HEAP_DESC {
        SizeInBytes: HEAP,
        Properties: heap_properties(kind),
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS | D3D12_HEAP_FLAG_CREATE_NOT_ZEROED,
    }
}

/// Heap creation descriptor for a D3D12-zeroed `Kind::Card` heap (`DEFAULT`,
/// `ALLOW_ONLY_BUFFERS`, intentionally omitting `CREATE_NOT_ZEROED`) backing
/// [`uav_buffer_zeroed`].
fn heap_desc_zeroed_card() -> D3D12_HEAP_DESC {
    D3D12_HEAP_DESC {
        SizeInBytes: HEAP,
        Properties: heap_properties(Kind::Card),
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    }
}

/// Free-piece tracker for a single 128 MiB [`Heap`].
struct FreeSpace {
    /// Dirty/non-zeroed free pieces inside `[0 .. virgin_at)`: offset to length,
    /// none touching another.
    free: BTreeMap<u64, u64>,
    /// Total bytes in `free` (dirty/non-zeroed free bytes inside `[0 .. virgin_at)`).
    free_bytes: u64,
    /// Conservative upper bound on the largest contiguous free piece in `free`.
    max_free: u64,
    /// Start offset of the untouched, D3D12-zeroed virgin tail `[virgin_at .. HEAP)`.
    /// Equal to `HEAP` for `CREATE_NOT_ZEROED` heaps or once all virgin bytes
    /// have been carved out. Monotonically non-decreasing so every byte in
    /// `[virgin_at .. HEAP)` is guaranteed untouched and zero-initialized by D3D12.
    virgin_at: u64,
}

impl FreeSpace {
    fn new_with_first_cut(len: u64) -> Self {
        let mut free = BTreeMap::new();
        let rem = HEAP - len;
        if rem > 0 {
            free.insert(len, rem);
        }
        Self { free, free_bytes: rem, max_free: rem, virgin_at: HEAP }
    }

    /// Creates a `FreeSpace` for a freshly-allocated D3D12-zeroed heap with
    /// `[0 .. len)` carved as its first virgin allocation and `[len .. HEAP)`
    /// remaining untouched and zero-initialized.
    fn new_zeroed_with_first_cut(len: u64) -> Self {
        Self { free: BTreeMap::new(), free_bytes: 0, max_free: 0, virgin_at: len }
    }

    #[inline]
    fn virgin_bytes(&self) -> u64 {
        HEAP - self.virgin_at
    }

    #[inline]
    fn total_free_bytes(&self) -> u64 {
        self.free_bytes + self.virgin_bytes()
    }

    #[inline]
    fn empty(&self) -> bool {
        self.total_free_bytes() == HEAP
    }

    /// Carves `len` untouched, D3D12-zeroed bytes from the virgin tail
    /// `[virgin_at .. HEAP)`, advancing `virgin_at` monotonically.
    #[inline]
    fn take_virgin(&mut self, len: u64) -> Option<u64> {
        if len == 0 || self.virgin_bytes() < len {
            return None;
        }
        let at = self.virgin_at;
        self.virgin_at += len;
        Some(at)
    }

    fn find_piece(&mut self, len: u64) -> Option<(u64, u64)> {
        if self.max_free < len {
            return None;
        }
        let mut observed_max = 0u64;
        for (&at, &n) in &self.free {
            if n >= len {
                return Some((at, n));
            }
            if n > observed_max {
                observed_max = n;
            }
        }
        self.max_free = observed_max;
        None
    }

    fn cut(&mut self, at: u64, n: u64, len: u64) {
        self.free.remove(&at);
        if n > len {
            self.free.insert(at + len, n - len);
        }
        self.free_bytes -= len;
        if self.free_bytes < self.max_free {
            self.max_free = self.free_bytes;
        }
    }

    fn put_back(&mut self, mut at: u64, mut len: u64) {
        self.free_bytes += len;
        if let Some((&before, &n)) = self.free.range(..at).next_back()
            && before + n == at
        {
            self.free.remove(&before);
            at = before;
            len += n;
        }
        if let Some(&n) = self.free.get(&(at + len)) {
            self.free.remove(&(at + len));
            len += n;
        }
        self.free.insert(at, len);
        if len > self.max_free {
            self.max_free = len;
        }
    }
}

/// Selects the fullest live heap with a dirty free piece of at least `len` bytes.
fn pick_fullest_mut<T>(
    heaps: &mut [Option<T>],
    mut space_of: impl FnMut(&mut T) -> &mut FreeSpace,
    len: u64,
) -> Option<(usize, u64, u64)> {
    let mut best: Option<(u64, usize, u64, u64)> = None;
    for (i, slot) in heaps.iter_mut().enumerate() {
        let Some(h) = slot.as_mut() else {
            continue;
        };
        let space = space_of(h);
        let free_total = space.total_free_bytes();
        if best.is_some_and(|(best_free, ..)| free_total >= best_free) {
            continue;
        }
        let Some((at, n)) = space.find_piece(len) else {
            continue;
        };
        best = Some((free_total, i, at, n));
    }
    best.map(|(_, i, at, n)| (i, at, n))
}

/// Selects the live heap with the smallest sufficient untouched virgin-zeroed
/// tail (`virgin_bytes() >= len`, earliest index on tie) and carves `len` bytes
/// monotonically from `virgin_at`.
fn pick_virgin_mut<T>(
    heaps: &mut [Option<T>],
    mut space_of: impl FnMut(&mut T) -> &mut FreeSpace,
    len: u64,
) -> Option<(usize, u64)> {
    let mut best: Option<(u64, usize)> = None;
    for (i, slot) in heaps.iter_mut().enumerate() {
        let Some(h) = slot.as_mut() else {
            continue;
        };
        let vb = space_of(h).virgin_bytes();
        if vb < len {
            continue;
        }
        if best.is_none_or(|(best_vb, _)| vb < best_vb) {
            best = Some((vb, i));
        }
    }
    let (_, i) = best?;
    let h = heaps[i].as_mut()?;
    let at = space_of(h).take_virgin(len)?;
    Some((i, at))
}

struct Heap {
    heap: ID3D12Heap,
    space: FreeSpace,
}

impl Heap {
    fn empty(&self) -> bool {
        self.space.empty()
    }
}

#[derive(Default)]
struct Pool {
    /// By number; `None`: released, the number free for the next heap made.
    heaps: Vec<Option<Heap>>,
    /// Said once: no more heaps of this kind can be made.
    refused: bool,
}
// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Pool {}

static POOLS: [Mutex<Pool>; KINDS] = [
    Mutex::new(Pool { heaps: Vec::new(), refused: false }),
    Mutex::new(Pool { heaps: Vec::new(), refused: false }),
    Mutex::new(Pool { heaps: Vec::new(), refused: false }),
    Mutex::new(Pool { heaps: Vec::new(), refused: false }),
    Mutex::new(Pool { heaps: Vec::new(), refused: false }),
];

/// Serializes cold 128 MiB `CreateHeap` calls per `Kind` so concurrent burst
/// allocations share a single newly created heap instead of racing into
/// redundant `CreateHeap` stalls.
static CREATE_LOCK: [Mutex<()>; KINDS] = [const { Mutex::new(()) }; KINDS];

/// Buffers placed, buffers given back, pieces lost (a buffer that took no
/// private data), heaps released.
static COUNT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn pool_lock(kind: Kind) -> std::sync::MutexGuard<'static, Pool> {
    POOLS[kind as usize].lock().unwrap_or_else(|e| e.into_inner())
}

/// Minimum VRAM headroom (`budget - used`) required before pre-warming
/// 128 MiB heaps (`4 GiB`).
pub(crate) const PREWARM_VRAM_MIN_HEADROOM: u64 = 4 << 30;
/// Minimum available host physical RAM required before pre-warming 128 MiB
/// heaps in legacy mode (`8 GiB`).
pub(crate) const PREWARM_RAM_MIN_HEADROOM: u64 = 8 << 30;
/// Minimum available host physical RAM required before pre-warming PC-backed
/// (`Upload`/`ReadBack`/`Shared`) 128 MiB heaps under `LARP_HEAPS_THRASH_OPT`
/// (`4 GiB`).
pub(crate) const PREWARM_PC_RAM_MIN_HEADROOM: u64 = 4 << 30;
/// Minimal host physical RAM safety floor for VRAM-backed (`Card`/`GpuUpload`)
/// pre-warming under `LARP_HEAPS_THRASH_OPT` (`2 GiB`), so 18+ GiB free VRAM
/// never stalls on Win11 standby/host-RAM fluctuations.
pub(crate) const PREWARM_CARD_RAM_MIN_HEADROOM: u64 = 2 << 30;
/// VRAM headroom (`budget - used > 4 GiB`) for moderate Card/GpuUpload spare retention.
const CARD_EXTRA_SPARE_HEADROOM_BYTES: u64 = 4 << 30;
/// VRAM headroom (`budget - used >= 8 GiB`) that unlocks the expanded idle
/// spare heap pool under `LARP_HEAPS_THRASH_OPT`.
pub(crate) const HIGH_VRAM_SPARE_HEADROOM_BYTES: u64 = 8 << 30;
/// Adapter dedicated VRAM threshold (`24 GiB`, e.g. RTX 5090 32 GB) for
/// raising background pre-warm targets.
pub(crate) const HIGH_VRAM_ADAPTER_BYTES: u64 = 24 << 30;
/// Commit-charge floor (`2 GiB` available pagefile) below which pre-warming
/// pauses and idle spares trim back to 1.
const COMMIT_PRESSURE_FLOOR_BYTES: u64 = 2 << 30;

/// Cached dedicated adapter VRAM reported at `Host` init (`init_prewarm`).
static ADAPTER_VRAM_BYTES: AtomicU64 = AtomicU64::new(0);

/// Lightweight cached host RAM and commit-pressure snapshot refreshed at most
/// every 250 ms so hot-path headroom checks never issue a syscall.
pub(crate) fn host_mem_telemetry() -> (Option<u64>, bool) {
    #[cfg(target_os = "windows")]
    {
        static EPOCH: OnceLock<std::time::Instant> = OnceLock::new();
        static LAST_MS: AtomicU64 = AtomicU64::new(0);
        static CACHED_AVAIL: AtomicU64 = AtomicU64::new(u64::MAX);
        static CACHED_PRESSURED: AtomicBool = AtomicBool::new(false);

        let now_ms = EPOCH.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1;
        let prev_ms = LAST_MS.load(Ordering::Relaxed);
        if (prev_ms == 0 || now_ms.saturating_sub(prev_ms) >= 250)
            && LAST_MS
                .compare_exchange(prev_ms, now_ms, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
            // SAFETY: plain data filled by `GlobalMemoryStatusEx`.
            let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
            m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            // SAFETY: sized structure.
            if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 {
                let pressured = m.ullTotalPageFile > 0 && m.ullAvailPageFile < COMMIT_PRESSURE_FLOOR_BYTES;
                CACHED_PRESSURED.store(pressured, Ordering::Relaxed);
                CACHED_AVAIL.store(m.ullAvailPhys, Ordering::Release);
            }
        }
        let avail = CACHED_AVAIL.load(Ordering::Acquire);
        let pressured = CACHED_PRESSURED.load(Ordering::Relaxed);
        (if avail == u64::MAX { None } else { Some(avail) }, pressured)
    }
    #[cfg(not(target_os = "windows"))]
    {
        (None, false)
    }
}

/// Pure helper computing the target number of background-preallocated 128 MiB
/// warm reserve heaps per `Kind` for a given adapter VRAM size, v2 toggle, and
/// `LARP_HEAPS_THRASH_OPT` toggle.
#[inline]
pub(crate) const fn prewarm_target_count_with_thrash(
    kind: Kind,
    adapter_vram_bytes: u64,
    v2_opt: bool,
    thrash_opt: bool,
) -> usize {
    if v2_opt && thrash_opt {
        if adapter_vram_bytes >= HIGH_VRAM_ADAPTER_BYTES {
            match kind {
                Kind::Card | Kind::GpuUpload => 6,
                Kind::Upload => 4,
                Kind::Shared => 3,
                Kind::ReadBack => 1,
            }
        } else {
            match kind {
                Kind::Card | Kind::Upload | Kind::GpuUpload => 3,
                Kind::Shared => 2,
                Kind::ReadBack => 1,
            }
        }
    } else if v2_opt {
        if adapter_vram_bytes >= HIGH_VRAM_ADAPTER_BYTES {
            match kind {
                Kind::Card | Kind::Upload | Kind::GpuUpload => 4,
                Kind::ReadBack | Kind::Shared => 1,
            }
        } else {
            match kind {
                Kind::Card | Kind::Upload | Kind::GpuUpload => 2,
                Kind::ReadBack | Kind::Shared => 1,
            }
        }
    } else {
        match kind {
            Kind::Card | Kind::Upload | Kind::GpuUpload => 2,
            Kind::ReadBack => 1,
            Kind::Shared => 0,
        }
    }
}

#[inline]
pub(crate) fn prewarm_target_count(kind: Kind) -> usize {
    prewarm_target_count_with_thrash(
        kind,
        ADAPTER_VRAM_BYTES.load(Ordering::Relaxed),
        alloc_stall_v2_opt_enabled(),
        heaps_thrash_opt_enabled(),
    )
}

/// Pure helper computing the target number of background-preallocated D3D12-zeroed
/// 128 MiB `Kind::Card` reserve heaps backing [`uav_buffer_zeroed`].
#[inline]
pub(crate) const fn zeroed_card_prewarm_target_for(
    adapter_vram_bytes: u64,
    uav_pool_opt: bool,
) -> usize {
    if !uav_pool_opt {
        return 0;
    }
    if adapter_vram_bytes >= HIGH_VRAM_ADAPTER_BYTES {
        2
    } else {
        1
    }
}

#[inline]
fn zeroed_card_prewarm_target() -> usize {
    zeroed_card_prewarm_target_for(
        ADAPTER_VRAM_BYTES.load(Ordering::Relaxed),
        uav_pool_opt_enabled(),
    )
}

/// Pure headroom gate deciding whether background pre-warming is permitted for
/// `kind` given current VRAM figures, available host physical RAM, host commit
/// pressure, adapter VRAM, v2 toggle, and `LARP_HEAPS_THRASH_OPT` toggle.
#[inline]
pub(crate) fn prewarm_headroom_ok_with_thrash(
    kind: Kind,
    vram: Option<crate::cardmem::Figures>,
    avail_phys_bytes: Option<u64>,
    commit_pressured: bool,
    adapter_vram_bytes: u64,
    v2_opt: bool,
    thrash_opt: bool,
) -> bool {
    if prewarm_target_count_with_thrash(kind, adapter_vram_bytes, v2_opt, thrash_opt) == 0 {
        return false;
    }
    if commit_pressured {
        return false;
    }
    if thrash_opt {
        return match kind.place() {
            crate::hostmem::Place::Card => {
                let vram_ok = match vram {
                    Some(f) => {
                        f.used < f.target()
                            && f.budget.saturating_sub(f.used) >= PREWARM_VRAM_MIN_HEADROOM
                    }
                    None => v2_opt,
                };
                let ram_ok = match avail_phys_bytes {
                    Some(ram) => ram >= PREWARM_CARD_RAM_MIN_HEADROOM,
                    None => v2_opt,
                };
                vram_ok && ram_ok
            }
            crate::hostmem::Place::Pc => match avail_phys_bytes {
                Some(ram) => ram >= PREWARM_PC_RAM_MIN_HEADROOM,
                None => v2_opt,
            },
        };
    }
    match vram {
        Some(f) => {
            if f.used >= f.target() || f.budget.saturating_sub(f.used) < PREWARM_VRAM_MIN_HEADROOM {
                return false;
            }
        }
        None if !v2_opt => return false,
        None => {}
    }
    match avail_phys_bytes {
        Some(ram) => ram >= PREWARM_RAM_MIN_HEADROOM,
        None => v2_opt,
    }
}

#[inline]
pub(crate) fn prewarm_headroom_now(kind: Kind) -> bool {
    let (avail_phys, commit_pressured) = host_mem_telemetry();
    prewarm_headroom_ok_with_thrash(
        kind,
        crate::cardmem::figures(),
        avail_phys,
        commit_pressured,
        ADAPTER_VRAM_BYTES.load(Ordering::Relaxed),
        alloc_stall_v2_opt_enabled(),
        heaps_thrash_opt_enabled(),
    )
}

/// Effective prewarm reserve target for `kind` given current headroom telemetry:
/// preserves the full target when [`prewarm_headroom_ok_with_thrash`] holds
/// (e.g. `>= 4 GiB` available RAM for `Place::Pc`), and allows a 1-heap
/// emergency reserve for `Kind::Upload` when `!commit_pressured` and
/// `avail_phys >= PREWARM_CARD_RAM_MIN_HEADROOM` (2 GiB) so `Upload` does not
/// starve into synchronous `CreateHeap` stalls when host RAM sits between
/// 2 GiB and 4 GiB.
#[inline]
pub(crate) fn effective_prewarm_target_with_thrash(
    kind: Kind,
    vram: Option<crate::cardmem::Figures>,
    avail_phys_bytes: Option<u64>,
    commit_pressured: bool,
    adapter_vram_bytes: u64,
    v2_opt: bool,
    thrash_opt: bool,
) -> usize {
    let full = prewarm_target_count_with_thrash(kind, adapter_vram_bytes, v2_opt, thrash_opt);
    if full == 0 || commit_pressured {
        return 0;
    }
    if prewarm_headroom_ok_with_thrash(
        kind,
        vram,
        avail_phys_bytes,
        commit_pressured,
        adapter_vram_bytes,
        v2_opt,
        thrash_opt,
    ) {
        return full;
    }
    if kind == Kind::Upload
        && avail_phys_bytes.is_some_and(|ram| ram >= PREWARM_CARD_RAM_MIN_HEADROOM)
    {
        return 1;
    }
    0
}

#[inline]
fn effective_prewarm_target_now(kind: Kind) -> usize {
    let (avail_phys, commit_pressured) = host_mem_telemetry();
    effective_prewarm_target_with_thrash(
        kind,
        crate::cardmem::figures(),
        avail_phys,
        commit_pressured,
        ADAPTER_VRAM_BYTES.load(Ordering::Relaxed),
        alloc_stall_v2_opt_enabled(),
        heaps_thrash_opt_enabled(),
    )
}

/// Number of empty spare heaps retained per `kind` before releasing an
/// emptied 128 MiB heap back to D3D12, incorporating `LARP_HEAPS_THRASH_OPT`.
#[inline]
pub(crate) fn spare_empty_heaps_for(
    kind: Kind,
    thrash_opt: bool,
    vram: Option<crate::cardmem::Figures>,
    avail_phys_bytes: Option<u64>,
    commit_pressured: bool,
) -> usize {
    if !thrash_opt || commit_pressured {
        return 1;
    }
    match kind.place() {
        crate::hostmem::Place::Card => match vram {
            Some(f) if f.used < f.target() => {
                let free = f.budget.saturating_sub(f.used);
                if free >= HIGH_VRAM_SPARE_HEADROOM_BYTES {
                    match kind {
                        Kind::Card => 8,
                        Kind::GpuUpload => 6,
                        _ => 1,
                    }
                } else if free > CARD_EXTRA_SPARE_HEADROOM_BYTES {
                    match kind {
                        Kind::Card => 4,
                        Kind::GpuUpload => 3,
                        _ => 1,
                    }
                } else {
                    1
                }
            }
            Some(_) => 1,
            None => match kind {
                Kind::Card | Kind::GpuUpload => 2,
                _ => 1,
            },
        },
        crate::hostmem::Place::Pc => {
            let ram_ok = avail_phys_bytes.is_none_or(|ram| ram >= PREWARM_PC_RAM_MIN_HEADROOM);
            if ram_ok {
                match kind {
                    Kind::Upload => 6,
                    Kind::Shared => 4,
                    Kind::ReadBack => 3,
                    _ => 1,
                }
            } else {
                match kind {
                    Kind::Upload | Kind::ReadBack => 2,
                    _ => 1,
                }
            }
        }
    }
}

/// Wrapper for an `ID3D12Heap` held in the warm reserve or handed to `larp-reaper`.
struct SendHeap(ID3D12Heap);
// SAFETY: `ID3D12Heap` is a free-threaded D3D12 COM object.
unsafe impl Send for SendHeap {}

/// Offloads `ID3D12Heap::Release` to `56e8ad0`'s existing bounded `larp-reaper`
/// worker (falling back to inline drop if disabled or saturated).
#[inline]
fn enqueue_heap_drop(heap: ID3D12Heap) {
    crate::host::reap_now(0, SendHeap(heap));
}

struct PrewarmReserve {
    heaps: [Vec<SendHeap>; KINDS],
}

impl PrewarmReserve {
    const fn new() -> Self {
        Self { heaps: [const { Vec::new() }; KINDS] }
    }
}

/// Separate from `POOLS` and `CREATE_LOCK` so foreground `take()` pops a
/// pre-warmed heap in `< 1 us` without blocking on `CreateHeap`.
/// Lock order: never acquire `POOLS` or `CREATE_LOCK` while holding
/// `PREWARM_RESERVE`.
static PREWARM_RESERVE: Mutex<PrewarmReserve> = Mutex::new(PrewarmReserve::new());
/// Lock-free mirror of `PREWARM_RESERVE.heaps[kind].len()`.
static PREWARM_COUNT: [AtomicUsize; KINDS] = [const { AtomicUsize::new(0) }; KINDS];

/// Dedicated warm reserve of freshly-created, D3D12-zeroed 128 MiB `Kind::Card`
/// heaps (created without `D3D12_HEAP_FLAG_CREATE_NOT_ZEROED`) for
/// [`uav_buffer_zeroed`]. Never accepts recycled dirty heaps.
static ZEROED_PREWARM_RESERVE: Mutex<Vec<SendHeap>> = Mutex::new(Vec::new());
/// Lock-free mirror of `ZEROED_PREWARM_RESERVE.len()`.
static ZEROED_PREWARM_COUNT: AtomicUsize = AtomicUsize::new(0);
/// Pending-mask bit in `PrewarmSignal` for replenishing `ZEROED_PREWARM_RESERVE`.
const PREWARM_BIT_CARD_ZEROED: u8 = 1u8 << KINDS;

struct PrewarmDevice(ID3D12Device);
// SAFETY: `ID3D12Device` is a free-threaded D3D12 COM object.
unsafe impl Send for PrewarmDevice {}
// SAFETY: as above.
unsafe impl Sync for PrewarmDevice {}

struct PrewarmSignal {
    pending_mask: Mutex<u8>,
    cvar: Condvar,
}

static PREWARM_WORKER: OnceLock<Option<PrewarmSignal>> = OnceLock::new();

fn prewarm_signal(device: &ID3D12Device) -> Option<&'static PrewarmSignal> {
    PREWARM_WORKER
        .get_or_init(|| {
            let dev = PrewarmDevice(device.clone());
            let spawned = std::thread::Builder::new()
                .name("larp-heap-prealloc".into())
                .spawn(move || prewarm_worker_loop(dev));
            match spawned {
                Ok(_) => Some(PrewarmSignal {
                    pending_mask: Mutex::new(0),
                    cvar: Condvar::new(),
                }),
                Err(e) => {
                    tracing::warn!(error = %e, "heaps: failed to spawn larp-heap-prealloc worker");
                    None
                }
            }
        })
        .as_ref()
}

/// Keep the startup reserve but allow a run to skip background replenishment.
/// Demand allocations still use the warmed heaps and the existing fallbacks.
#[inline]
fn prewarm_refill_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        let enabled = std::env::var_os("LARP_HEAP_PREWARM_REFILL").is_none_or(|v| v != "0");
        tracing::info!(enabled, "buffer heap: background reserve refill");
        enabled
    })
}

#[inline]
fn upload_prewarm_refill_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        let enabled = std::env::var_os("LARP_HEAP_PREWARM_UPLOAD_REFILL").is_some_and(|v| v != "0");
        tracing::info!(enabled, "buffer heap: upload reserve refill");
        enabled
    })
}

/// Reuse startup and emptied heaps for staging even when the driver is
/// too busy for speculative Shared or ReadBack heap creation.
fn reserve_host_staging_before_play() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("LARP_HEAP_HOST_STAGING_START_ONLY").is_some_and(|v| v == "1"))
}

fn host_staging(kind: Kind) -> bool {
    matches!(kind, Kind::Shared | Kind::ReadBack)
}

/// A successful suballocation need not replenish the upload heap reserve
/// while another heap is ready or the active pool can absorb an arena.
fn upload_refill_on_growth() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        let enabled = std::env::var_os("LARP_HEAP_UPLOAD_REFILL_ON_GROWTH").is_some_and(|v| v == "1");
        tracing::info!(enabled, "buffer heap: upload refill on pool growth or exhaustion");
        enabled
    })
}

fn should_nudge_upload_from_pool(pool: &mut Pool, last_len: u64, ready_heaps: usize) -> bool {
    // Keep a typical 32 MiB streamed upload arena in view even when the
    // request that just succeeded was a small slice of the same pool.
    let needed = last_len.max(32 << 20);
    ready_heaps == 0 && !pool.heaps.iter_mut().flatten().any(|heap| heap.space.find_piece(needed).is_some())
}

/// Adaptive pacing for speculative upload heap creation. When a creation
/// stalls, keep using any ready heaps and give the graphics driver time
/// to catch up before the worker attempts another.
fn upload_refill_backoff() -> Option<&'static AtomicU64> {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    static UNTIL: AtomicU64 = AtomicU64::new(0);
    (*ENABLED.get_or_init(|| {
        std::env::var_os("LARP_HEAP_UPLOAD_REFILL_BACKOFF").is_some_and(|value| value == "1")
    })).then_some(&UNTIL)
}

fn upload_refill_delay_ms(duration: std::time::Duration) -> Option<u64> {
    let elapsed = duration.as_millis();
    (elapsed >= 8).then(|| (elapsed * 4).clamp(64, 400) as u64)
}

static COMMITTED_CREATES: AtomicUsize = AtomicUsize::new(0);
static COMMITTED_CREATE_BACKOFF_UNTIL: AtomicU64 = AtomicU64::new(0);

fn upload_refill_yields_to_commits() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("LARP_HEAP_UPLOAD_REFILL_YIELD_TO_COMMITS").is_some_and(|value| value == "1")
    })
}

fn upload_refill_blocked_by_commit() -> bool {
    upload_refill_yields_to_commits()
        && (COMMITTED_CREATES.load(Ordering::Acquire) != 0
            || crate::host::now_ms() < COMMITTED_CREATE_BACKOFF_UNTIL.load(Ordering::Relaxed))
}

pub(crate) struct CommittedCreate(std::time::Instant);

/// Prioritize synchronous title allocations over speculative upload reserves.
/// Demand creation and the startup fill never wait on this accounting.
pub(crate) fn committed_create() -> Option<CommittedCreate> {
    if !upload_refill_yields_to_commits() {
        return None;
    }
    COMMITTED_CREATES.fetch_add(1, Ordering::AcqRel);
    Some(CommittedCreate(std::time::Instant::now()))
}

impl Drop for CommittedCreate {
    fn drop(&mut self) {
        if let Some(delay) = upload_refill_delay_ms(self.0.elapsed()) {
            let _zone = larp_tracy::zone!("buffer heap prewarm: back off after committed create", "delay_ms={delay}");
            COMMITTED_CREATE_BACKOFF_UNTIL.fetch_max(crate::host::now_ms().saturating_add(delay), Ordering::Release);
        }
        COMMITTED_CREATES.fetch_sub(1, Ordering::AcqRel);
    }
}

#[inline]
fn nudge_prewarm(device: &ID3D12Device, kind: Kind) {
    let target = effective_prewarm_target_now(kind);
    if target == 0
        || PREWARM_COUNT[kind as usize].load(Ordering::Relaxed) >= target
        || !prewarm_refill_enabled()
        || (host_staging(kind) && reserve_host_staging_before_play())
        || (kind == Kind::Upload && !upload_prewarm_refill_enabled())
        || (kind == Kind::Upload && upload_refill_blocked_by_commit())
        || (kind == Kind::Upload && upload_refill_backoff().is_some_and(|until| {
            crate::host::now_ms() < until.load(Ordering::Relaxed)
        }))
    {
        return;
    }
    nudge_prewarm_slow(device, kind);
}

#[cold]
#[inline(never)]
fn nudge_prewarm_slow(device: &ID3D12Device, kind: Kind) {
    let Some(sig) = prewarm_signal(device) else {
        return;
    };
    let bit = 1u8 << (kind as usize);
    let mut mask = sig.pending_mask.lock().unwrap_or_else(|e| e.into_inner());
    if (*mask & bit) == 0 {
        *mask |= bit;
        sig.cvar.notify_one();
    }
}

fn pop_prewarmed_heap(kind: Kind) -> Option<ID3D12Heap> {
    if PREWARM_COUNT[kind as usize].load(Ordering::Acquire) == 0 {
        return None;
    }
    let mut reserve = PREWARM_RESERVE.lock().unwrap_or_else(|e| e.into_inner());
    let popped = reserve.heaps[kind as usize].pop();
    if popped.is_some() {
        PREWARM_COUNT[kind as usize].store(reserve.heaps[kind as usize].len(), Ordering::Release);
    }
    popped.map(|w| w.0)
}

fn drain_prewarm_kind(kind: Kind) {
    if PREWARM_COUNT[kind as usize].load(Ordering::Acquire) == 0 {
        return;
    }
    let drained: Vec<SendHeap> = {
        let mut reserve = PREWARM_RESERVE.lock().unwrap_or_else(|e| e.into_inner());
        let v = std::mem::take(&mut reserve.heaps[kind as usize]);
        PREWARM_COUNT[kind as usize].store(0, Ordering::Release);
        v
    };
    for h in drained {
        crate::hostmem::heap_of_pieces_gone(kind.place(), HEAP);
        COUNT[3].fetch_add(1, Ordering::Relaxed);
        enqueue_heap_drop(h.0);
    }
}

#[inline]
fn nudge_zeroed_prewarm(device: &ID3D12Device) {
    if !alloc_prewarm_opt_enabled() || !uav_pool_opt_enabled() || !zeroed_prewarm_refill_enabled() {
        return;
    }
    let target = zeroed_card_prewarm_target();
    if target == 0 || ZEROED_PREWARM_COUNT.load(Ordering::Relaxed) >= target || !prewarm_refill_enabled() {
        return;
    }
    static WORKER_HEADROOM: OnceLock<bool> = OnceLock::new();
    let worker_checks_headroom = *WORKER_HEADROOM.get_or_init(|| {
        std::env::var_os("LARP_ZEROED_PREWARM_WORKER_HEADROOM").is_some_and(|v| v == "1")
    });
    if !worker_checks_headroom {
        let _zone = larp_tracy::zone!("buffer heap: check zeroed reserve headroom on caller");
        if !prewarm_headroom_now(Kind::Card) {
            return;
        }
    }
    nudge_zeroed_prewarm_slow(device);
}

fn zeroed_prewarm_refill_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        let enabled = std::env::var_os("LARP_HEAP_PREWARM_ZEROED_REFILL").is_none_or(|value| value != "0");
        tracing::info!(enabled, "buffer heap: zeroed reserve refill");
        enabled
    })
}

#[cold]
#[inline(never)]
fn nudge_zeroed_prewarm_slow(device: &ID3D12Device) {
    let Some(sig) = prewarm_signal(device) else {
        return;
    };
    let mut mask = sig.pending_mask.lock().unwrap_or_else(|e| e.into_inner());
    if (*mask & PREWARM_BIT_CARD_ZEROED) == 0 {
        *mask |= PREWARM_BIT_CARD_ZEROED;
        sig.cvar.notify_one();
    }
}

fn pop_zeroed_prewarmed_heap() -> Option<ID3D12Heap> {
    if ZEROED_PREWARM_COUNT.load(Ordering::Acquire) == 0 {
        return None;
    }
    let mut reserve = ZEROED_PREWARM_RESERVE.lock().unwrap_or_else(|e| e.into_inner());
    let popped = reserve.pop();
    if popped.is_some() {
        ZEROED_PREWARM_COUNT.store(reserve.len(), Ordering::Release);
    }
    popped.map(|w| w.0)
}

fn drain_zeroed_prewarm() {
    if ZEROED_PREWARM_COUNT.load(Ordering::Acquire) == 0 {
        return;
    }
    let drained: Vec<SendHeap> = {
        let mut reserve = ZEROED_PREWARM_RESERVE.lock().unwrap_or_else(|e| e.into_inner());
        let v = std::mem::take(&mut *reserve);
        ZEROED_PREWARM_COUNT.store(0, Ordering::Release);
        v
    };
    for h in drained {
        crate::hostmem::heap_of_pieces_gone(Kind::Card.place(), HEAP);
        COUNT[3].fetch_add(1, Ordering::Relaxed);
        enqueue_heap_drop(h.0);
    }
}

/// Attempts to recycle an already-resident emptied 128 MiB `ID3D12Heap` into
/// `PREWARM_RESERVE` (with zero D3D12 `Release`/`CreateHeap` and no `hostmem`
/// delta) if `kind`'s warm reserve is below target and headroom permits.
fn try_recycle_empty_to_prewarm(kind: Kind, heap: ID3D12Heap) -> Result<(), ID3D12Heap> {
    if !alloc_prewarm_opt_enabled() || !heaps_thrash_opt_enabled() {
        return Err(heap);
    }
    let target = effective_prewarm_target_now(kind);
    let idx = kind as usize;
    if target == 0 || PREWARM_COUNT[idx].load(Ordering::Relaxed) >= target {
        return Err(heap);
    }
    let mut reserve = PREWARM_RESERVE.lock().unwrap_or_else(|e| e.into_inner());
    if reserve.heaps[idx].len() < target {
        reserve.heaps[idx].push(SendHeap(heap));
        PREWARM_COUNT[idx].store(reserve.heaps[idx].len(), Ordering::Release);
        Ok(())
    } else {
        Err(heap)
    }
}

/// Eagerly records adapter VRAM and spawns/nudges `larp-heap-prealloc` at
/// `Host` init so initial 128 MiB heaps are pre-warmed before the first 3D
/// allocation burst arrives.
pub(crate) fn init_prewarm(device: &ID3D12Device, adapter_vram_bytes: u64) {
    ADAPTER_VRAM_BYTES.store(adapter_vram_bytes, Ordering::Relaxed);
    let v2_opt = alloc_stall_v2_opt_enabled();
    let uav_opt = uav_pool_opt_enabled();
    if !alloc_prewarm_opt_enabled() || (!v2_opt && !uav_opt) {
        return;
    }
    let Some(sig) = prewarm_signal(device) else {
        return;
    };
    let thrash_opt = heaps_thrash_opt_enabled();
    let mut bits = 0u8;
    if v2_opt {
        for idx in 0..KINDS {
            if let Some(kind) = kind_from_index(idx)
                && !(host_staging(kind) && reserve_host_staging_before_play())
                && prewarm_target_count_with_thrash(kind, adapter_vram_bytes, true, thrash_opt) > 0
            {
                bits |= 1u8 << idx;
            }
        }
    }
    if zeroed_card_prewarm_target_for(adapter_vram_bytes, uav_opt) > 0 {
        bits |= PREWARM_BIT_CARD_ZEROED;
    }
    if bits != 0 {
        let mut mask = sig.pending_mask.lock().unwrap_or_else(|e| e.into_inner());
        if (*mask & bits) != bits {
            *mask |= bits;
            sig.cvar.notify_one();
        }
    }
}

/// Extra 128 MiB upload heaps for the pipeline warmup hold, bounded by
/// both the explicit target and available RAM. The normal pressure path
/// continues to trim this reserve and demand may use it immediately.
fn upload_reserve_after_pipelines(default: usize) -> usize {
    let requested = std::env::var("LARP_HEAP_UPLOAD_START_RESERVE")
        .ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    let (available, commit_pressured) = host_mem_telemetry();
    upload_start_target(default, requested, available, commit_pressured)
}

fn upload_start_target(default: usize, requested: usize, available: Option<u64>, commit_pressured: bool) -> usize {
    if default == 0 || commit_pressured {
        return default;
    }
    let budget = available
        .map(|bytes| bytes.saturating_sub(PREWARM_PC_RAM_MIN_HEADROOM) / HEAP)
        .unwrap_or(0);
    // At most 2 GiB for this one-time reserve, under the same pressure gate.
    default.max(requested.min(budget.min(16) as usize))
}

/// Replenish the upload reserve while the title is still held at the end
/// of pipeline warmup. Startup allocation may have skipped it under pressure.
pub(crate) fn prewarm_upload_after_pipelines() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if !std::env::var_os("LARP_HEAP_PREWARM_UPLOAD_AFTER_PIPELINES").is_none_or(|value| value == "1")
        || upload_prewarm_refill_enabled()
        || !alloc_prewarm_opt_enabled()
    {
        return;
    }
    let Some(host) = crate::host::initialized(crate::host::host_cell()) else {
        return;
    };
    ONCE.call_once(|| {
        let kind = Kind::Upload;
        let idx = kind as usize;
        let target = upload_reserve_after_pipelines(effective_prewarm_target_now(kind));
        let before = PREWARM_COUNT[idx].load(Ordering::Acquire);
        fill_prewarm_kind(&host.device, kind, target, false);
        let after = PREWARM_COUNT[idx].load(Ordering::Acquire);
        tracing::info!(before, after, target, "buffer heap: upload reserve after pipeline warmup");
    });
}

pub(crate) fn prewarm_host_staging_after_pipelines() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if !reserve_host_staging_before_play() || !alloc_prewarm_opt_enabled() {
        return;
    }
    let Some(host) = crate::host::initialized(crate::host::host_cell()) else { return };
    ONCE.call_once(|| {
        for kind in [Kind::ReadBack, Kind::Shared] {
            let idx = kind as usize;
            let target = effective_prewarm_target_now(kind);
            let before = PREWARM_COUNT[idx].load(Ordering::Acquire);
            fill_prewarm_kind(&host.device, kind, target, false);
            let after = PREWARM_COUNT[idx].load(Ordering::Acquire);
            tracing::info!(?kind, before, after, target, "buffer heap: host staging reserve after pipeline warmup");
        }
    });
}

/// Fill virgin zeroed ranges while the title is held after pipeline warmup.
/// Used when render-time refill is disabled.
pub(crate) fn prewarm_zeroed_after_pipelines() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if !std::env::var_os("LARP_HEAP_PREWARM_ZEROED_AFTER_PIPELINES").is_some_and(|value| value == "1")
        || zeroed_prewarm_refill_enabled()
        || !alloc_prewarm_opt_enabled()
        || !uav_pool_opt_enabled()
    {
        return;
    }
    let Some(host) = crate::host::initialized(crate::host::host_cell()) else {
        return;
    };
    ONCE.call_once(|| {
        let target = zeroed_card_prewarm_target();
        let before = ZEROED_PREWARM_COUNT.load(Ordering::Acquire);
        fill_zeroed_prewarm(&host.device, target);
        let after = ZEROED_PREWARM_COUNT.load(Ordering::Acquire);
        tracing::info!(before, after, target, "buffer heap: zeroed reserve after pipeline warmup");
    });
}

fn fill_prewarm_kind(device: &ID3D12Device, kind: Kind, target: usize, pace: bool) {
    let idx = kind as usize;
    let backoff = if pace && kind == Kind::Upload { upload_refill_backoff() } else { None };
    while PREWARM_COUNT[idx].load(Ordering::Acquire) < target {
        if backoff.is_some_and(|until| crate::host::now_ms() < until.load(Ordering::Relaxed)) {
            break;
        }
        let current_target = effective_prewarm_target_now(kind);
        let current_target = if !pace && kind == Kind::Upload {
            upload_reserve_after_pipelines(current_target).min(target)
        } else {
            current_target
        };
        if !alloc_prewarm_opt_enabled()
            || PREWARM_COUNT[idx].load(Ordering::Acquire) >= current_target
            || pool_lock(kind).refused
        {
            break;
        }
        let desc = heap_desc(kind);
        let mut heap: Option<ID3D12Heap> = None;
        let start = backoff.map(|_| std::time::Instant::now());
        let made = {
            if pace && kind == Kind::Upload && upload_refill_blocked_by_commit() {
                let _zone = larp_tracy::zone!("buffer heap prewarm: yield to committed create");
                break;
            }
            let _zone = larp_tracy::zone!("buffer heap prewarm: CreateHeap", "kind={kind:?}");
            // SAFETY: plain heap creation on the live device, outside pool and reserve locks.
            unsafe { device.CreateHeap(&desc, &mut heap) }
        };
        if let (Some(until), Some(delay)) = (backoff, start.and_then(|at| upload_refill_delay_ms(at.elapsed()))) {
            until.store(crate::host::now_ms().saturating_add(delay), Ordering::Relaxed);
            let _zone = larp_tracy::zone!("buffer heap prewarm: defer upload refill", "delay_ms={delay}");
        }
        let Some(heap) = made.ok().and(heap) else {
            break;
        };
        crate::made::at("heap of placed buffers (prewarm)", HEAP);
        crate::hostmem::heap_of_pieces(kind.place(), HEAP);
        crate::host::name(&heap, || "a prewarmed heap of placed buffers".into());

        let overflow = {
            let mut reserve = PREWARM_RESERVE.lock().unwrap_or_else(|e| e.into_inner());
            if reserve.heaps[idx].len() < target {
                reserve.heaps[idx].push(SendHeap(heap));
                PREWARM_COUNT[idx].store(reserve.heaps[idx].len(), Ordering::Release);
                None
            } else {
                Some(heap)
            }
        };
        if let Some(extra) = overflow {
            crate::hostmem::heap_of_pieces_gone(kind.place(), HEAP);
            COUNT[3].fetch_add(1, Ordering::Relaxed);
            enqueue_heap_drop(extra);
            break;
        }
    }
}

fn prewarm_worker_loop(dev: PrewarmDevice) {
    #[cfg(target_os = "windows")]

    let device = dev.0;
    let sig = loop {
        if let Some(Some(sig)) = PREWARM_WORKER.get() {
            break sig;
        }
        std::thread::yield_now();
    };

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


        for idx in 0..KINDS {
            if (mask & (1u8 << idx)) == 0 {
                continue;
            }
            let Some(kind) = kind_from_index(idx) else {
                continue;
            };
            if prewarm_target_count(kind) == 0 {
                continue;
            }
            if kind == Kind::GpuUpload && !gpu_upload_supported(&device) {
                continue;
            }
            let target = effective_prewarm_target_now(kind);
            if pool_lock(kind).refused || target == 0 {
                drain_prewarm_kind(kind);
                continue;
            }

            fill_prewarm_kind(&device, kind, target, true);
        }

        if (mask & PREWARM_BIT_CARD_ZEROED) != 0 {
            let target = zeroed_card_prewarm_target();
            if target == 0 {
                continue;
            }
            let can_prewarm = {
                let _zone = larp_tracy::zone!("buffer heap: check zeroed reserve headroom on worker");
                !pool_lock(Kind::Card).refused && prewarm_headroom_now(Kind::Card)
            };
            if !can_prewarm {
                drain_zeroed_prewarm();
                continue;
            }
            fill_zeroed_prewarm(&device, target);
        }
    }
}

fn fill_zeroed_prewarm(device: &ID3D12Device, target: usize) {
    while ZEROED_PREWARM_COUNT.load(Ordering::Acquire) < target {
        if !alloc_prewarm_opt_enabled()
            || !uav_pool_opt_enabled()
            || !prewarm_headroom_now(Kind::Card)
            || pool_lock(Kind::Card).refused
        {
            break;
        }
        let desc = heap_desc_zeroed_card();
        let mut heap: Option<ID3D12Heap> = None;
        let made = {
            let _zone = larp_tracy::zone!("buffer heap prewarm: CreateHeap zeroed");
            // SAFETY: plain zeroed heap creation on live device, outside all locks.
            unsafe { device.CreateHeap(&desc, &mut heap) }
        };
        let Some(heap) = made.ok().and(heap) else {
            break;
        };
        crate::made::at("heap of placed zeroed buffers (prewarm)", HEAP);
        crate::hostmem::heap_of_pieces(Kind::Card.place(), HEAP);
        crate::host::name(&heap, || "a prewarmed zeroed heap of placed buffers".into());

        let overflow = {
            let mut reserve = ZEROED_PREWARM_RESERVE.lock().unwrap_or_else(|e| e.into_inner());
            if reserve.len() < target {
                reserve.push(SendHeap(heap));
                ZEROED_PREWARM_COUNT.store(reserve.len(), Ordering::Release);
                None
            } else {
                Some(heap)
            }
        };
        if let Some(extra) = overflow {
            crate::hostmem::heap_of_pieces_gone(Kind::Card.place(), HEAP);
            COUNT[3].fetch_add(1, Ordering::Relaxed);
            enqueue_heap_drop(extra);
            break;
        }
    }
}

fn take_from_pool_locked(pool: &mut Pool, len: u64) -> Option<(ID3D12Heap, usize, u64)> {
    let (i, at, n) = pick_fullest_mut(&mut pool.heaps, |h| &mut h.space, len)?;
    let h = pool.heaps[i].as_mut()?;
    h.space.cut(at, n, len);
    Some((h.heap.clone(), i, at))
}

#[track_caller]
fn take(device: &ID3D12Device, kind: Kind, len: u64) -> Option<(ID3D12Heap, usize, u64)> {
    if kind == Kind::GpuUpload && !gpu_upload_supported(device) {
        return None;
    }
    {
        let mut pool = pool_lock(kind);
        if let Some(found) = take_from_pool_locked(&mut pool, len) {
            let refill = kind != Kind::Upload || !upload_refill_on_growth()
                || should_nudge_upload_from_pool(
                    &mut pool,
                    len,
                    PREWARM_COUNT[Kind::Upload as usize].load(Ordering::Acquire),
                );
            drop(pool);
            if refill {
                nudge_prewarm(device, kind);
            }
            return Some(found);
        }
        if pool.refused {
            return None;
        }
    }
    if alloc_prewarm_opt_enabled()
        && let Some(heap) = pop_prewarmed_heap(kind)
    {
        nudge_prewarm(device, kind);
        let made = Heap { heap: heap.clone(), space: FreeSpace::new_with_first_cut(len) };
        let mut pool = pool_lock(kind);
        let number = match pool.heaps.iter().position(Option::is_none) {
            Some(i) => {
                pool.heaps[i] = Some(made);
                i
            }
            None => {
                pool.heaps.push(Some(made));
                pool.heaps.len() - 1
            }
        };
        return Some((heap, number, 0));
    }
    let res = take_create_heap_slow(device, kind, len);
    if res.is_some() {
        nudge_prewarm(device, kind);
    }
    res
}

#[cold]
#[inline(never)]
#[track_caller]
fn take_create_heap_slow(device: &ID3D12Device, kind: Kind, len: u64) -> Option<(ID3D12Heap, usize, u64)> {
    let _create_guard = CREATE_LOCK[kind as usize].lock().unwrap_or_else(|e| e.into_inner());
    let (pool_heaps_total, pool_empty_total) = {
        let mut pool = pool_lock(kind);
        if let Some(found) = take_from_pool_locked(&mut pool, len) {
            return Some(found);
        }
        if pool.refused {
            return None;
        }
        (
            pool.heaps.iter().flatten().count(),
            pool.heaps.iter().flatten().filter(|h| h.empty()).count(),
        )
    };
    if heaps_thrash_opt_enabled()
        && alloc_prewarm_opt_enabled()
        && let Some(heap) = pop_prewarmed_heap(kind)
    {
        nudge_prewarm(device, kind);
        let made = Heap { heap: heap.clone(), space: FreeSpace::new_with_first_cut(len) };
        let mut pool = pool_lock(kind);
        let number = match pool.heaps.iter().position(Option::is_none) {
            Some(i) => {
                pool.heaps[i] = Some(made);
                i
            }
            None => {
                pool.heaps.push(Some(made));
                pool.heaps.len() - 1
            }
        };
        return Some((heap, number, 0));
    }
    let prewarm_count = PREWARM_COUNT[kind as usize].load(Ordering::Relaxed);
    let prewarm_target = prewarm_target_count(kind);
    let headroom_ok = prewarm_headroom_now(kind);
    let vram_free_mib = crate::cardmem::figures().map(|f| f.budget.saturating_sub(f.used) >> 20);
    let (avail_phys, commit_pressured) = host_mem_telemetry();
    let avail_phys_mib = avail_phys.map(|b| b >> 20);
    let desc = heap_desc(kind);
    let mut heap: Option<ID3D12Heap> = None;
    let t0 = std::time::Instant::now();
    // SAFETY: plain creation.
    let made = unsafe { device.CreateHeap(&desc, &mut heap) };
    let elapsed_us = t0.elapsed().as_micros() as u64;
    crate::host::spike_diag_add_heap_res_us(elapsed_us);
    tracing::info!(
        kind = ?kind,
        len_kib = len >> 10,
        elapsed_ms = elapsed_us as f64 / 1000.0,
        prewarm_empty = prewarm_count == 0,
        prewarm_count,
        prewarm_target,
        headroom_ok,
        commit_pressured,
        vram_free_mib = ?vram_free_mib,
        avail_phys_mib = ?avail_phys_mib,
        pool_heaps = pool_heaps_total,
        pool_empty = pool_empty_total,
        "heaps::CreateHeap synchronous miss"
    );
    let Some(heap) = made.ok().and(heap) else {
        let mut pool = pool_lock(kind);
        if !pool.refused {
            pool.refused = true;
            tracing::warn!(kind = kind as usize, "no heap for placed buffers: buffers of this kind are committed from now on");
        }
        return None;
    };
    crate::made::at("heap of placed buffers", HEAP);
    crate::hostmem::heap_of_pieces(kind.place(), HEAP);
    crate::host::name(&heap, || "a heap of placed buffers".into());
    let made = Heap { heap: heap.clone(), space: FreeSpace::new_with_first_cut(len) };
    let mut pool = pool_lock(kind);
    let number = match pool.heaps.iter().position(Option::is_none) {
        Some(i) => {
            pool.heaps[i] = Some(made);
            i
        }
        None => {
            pool.heaps.push(Some(made));
            pool.heaps.len() - 1
        }
    };
    Some((heap, number, 0))
}

/// Gives a placed buffer's piece back ([`put_back`]), counted.
fn give(kind: Kind, heap: usize, at: u64, len: u64) {
    put_back(kind, heap, at, len);
    COUNT[1].fetch_add(1, Ordering::Relaxed);
}

#[cold]
#[inline(never)]
fn drop_released_heap_slow(kind: Kind, h: Heap) {
    crate::hostmem::heap_of_pieces_gone(kind.place(), HEAP);
    COUNT[3].fetch_add(1, Ordering::Relaxed);
    enqueue_heap_drop(h.heap);
}

/// A piece free again: joined with the free pieces beside it. A heap it
/// leaves empty beyond `keep_spares` is recycled into `PREWARM_RESERVE` (if
/// not refused and below target) or dropped off-thread via `larp-reaper`.
fn put_back(kind: Kind, heap: usize, at: u64, len: u64) {
    let thrash_opt = heaps_thrash_opt_enabled();
    let vram = crate::cardmem::figures();
    let (avail_phys, commit_pressured) = host_mem_telemetry();
    let keep_spares = spare_empty_heaps_for(kind, thrash_opt, vram, avail_phys, commit_pressured);
    let (released, refused) = {
        let mut pool = pool_lock(kind);
        let Some(Some(h)) = pool.heaps.get_mut(heap) else { return };
        h.space.put_back(at, len);
        let released = if pool.heaps[heap].as_ref().is_some_and(Heap::empty) {
            let other_empty = pool
                .heaps
                .iter()
                .enumerate()
                .filter(|&(i, h)| i != heap && h.as_ref().is_some_and(Heap::empty))
                .count();
            if other_empty >= keep_spares {
                pool.heaps[heap].take()
            } else {
                None
            }
        } else {
            None
        };
        (released, pool.refused)
    };
    if let Some(h) = released {
        if refused {
            drop_released_heap_slow(kind, h);
        } else {
            match try_recycle_empty_to_prewarm(kind, h.heap) {
                Ok(()) => {}
                Err(raw_heap) => {
                    drop_released_heap_slow(kind, Heap { heap: raw_heap, space: h.space });
                }
            }
        }
    }
    if PREWARM_COUNT[kind as usize].load(Ordering::Relaxed) > 0 && !prewarm_headroom_now(kind) {
        drain_prewarm_kind(kind);
    }
    if kind == Kind::Card
        && ZEROED_PREWARM_COUNT.load(Ordering::Relaxed) > 0
        && !prewarm_headroom_now(Kind::Card)
    {
        drain_zeroed_prewarm();
    }
}

/// The piece a placed buffer lies in, given back when the host destroys the
/// buffer: private data of the buffer, a minimal COM object (its first
/// field the table of `IUnknown`'s three methods). Its bytes are counted in
/// `pool` (`crate::hostmem`) while it is taken.
#[repr(C)]
struct Piece {
    methods: &'static Methods,
    refs: AtomicU32,
    pool: crate::hostmem::Pool,
    kind: Kind,
    heap: usize,
    at: u64,
    len: u64,
}

#[repr(C)]
struct Methods {
    query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

static METHODS: Methods = Methods { query: Piece::query, add_ref: Piece::add_ref, release: Piece::release };

/// The key of a [`Piece`] in a buffer's private data.
const KEY: GUID = GUID::from_u128(0x8f3a_2c51_6d0b_4e7a_9c14_5b2e_71d8_a6f3);

impl Piece {
    unsafe extern "system" fn query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
        if out.is_null() {
            return windows::Win32::Foundation::E_POINTER;
        }
        // SAFETY: the caller's pointers; `this` is a live `Piece`.
        unsafe {
            if !iid.is_null() && *iid == IUnknown::IID {
                Piece::add_ref(this);
                *out = this;
                return windows::Win32::Foundation::S_OK;
            }
            *out = std::ptr::null_mut();
        }
        windows::Win32::Foundation::E_NOINTERFACE
    }

    unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
        // SAFETY: a live `Piece`.
        unsafe { &*this.cast::<Piece>() }.refs.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: *mut c_void) -> u32 {
        // SAFETY: a live `Piece`.
        let left = unsafe { &*this.cast::<Piece>() }.refs.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            // SAFETY: the last reference: made by `Box::into_raw` in `buffer`.
            let piece = unsafe { Box::from_raw(this.cast::<Piece>()) };
            crate::hostmem::piece_back(piece.pool, piece.kind.place(), piece.len);
            give(piece.kind, piece.heap, piece.at, piece.len);
        }
        left
    }
}

/// A buffer of `size` bytes of `kind` for `pool`, placed in a heap of ours,
/// starting in `state` with `flags`; `None` where it is too large for one
/// or no heap can be made (the caller makes a committed one, as before).
/// Its bytes are not zeroed.
#[track_caller]
pub(crate) fn buffer(
    device: &ID3D12Device,
    kind: Kind,
    pool: crate::hostmem::Pool,
    size: u64,
    state: D3D12_RESOURCE_STATES,
    flags: D3D12_RESOURCE_FLAGS,
) -> Option<ID3D12Resource> {
    let len = size.max(1).next_multiple_of(STEP);
    if len > effective_most(alloc_stall_v2_opt_enabled()) {
        return None;
    }
    let (heap, number, at) = take(device, kind, len)?;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a heap of ours and a piece of it nothing else lies in.
    let placed = unsafe { device.CreatePlacedResource(&heap, at, &desc, state, None, &mut made) };
    let Some(buffer) = placed.as_ref().ok().and(made) else {
        give(kind, number, at, len);
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::warn!(
                error = ?placed.err(),
                size,
                kind = kind as usize,
                "a buffer could not be placed in a heap of ours: committed instead (said once)"
            );
        });
        return None;
    };
    let piece = Box::into_raw(Box::new(Piece {
        methods: &METHODS,
        refs: AtomicU32::new(1),
        pool,
        kind,
        heap: number,
        at,
        len,
    }));
    // SAFETY: a COM object of ours, its first field its method table; the
    // `IUnknown` made here owns the reference it was made with.
    let unknown = unsafe { IUnknown::from_raw(piece.cast()) };
    // SAFETY: a plain call on a live buffer; the host takes a reference of
    // its own, and releases it when it destroys the buffer.
    if unsafe { buffer.SetPrivateDataInterface(&KEY, &unknown) }.is_err() {
        std::mem::forget(unknown);
        COUNT[2].fetch_add(1, Ordering::Relaxed);
    }
    crate::hostmem::piece(pool, kind.place(), len);
    COUNT[0].fetch_add(1, Ordering::Relaxed);
    Some(buffer)
}

/// Allocates `len` (64 KiB-aligned, `<= HEAP`) untouched, D3D12-zeroed bytes
/// from a virgin tail in `POOLS[Kind::Card]` or from `ZEROED_PREWARM_RESERVE`.
/// Never blocks on a synchronous `CreateHeap`; nudges `larp-heap-prealloc`
/// off-thread to replenish the zeroed reserve.
fn take_zeroed_card(device: &ID3D12Device, len: u64) -> Option<(ID3D12Heap, usize, u64)> {
    if len == 0 || len > HEAP {
        return None;
    }
    {
        let mut pool = pool_lock(Kind::Card);
        if let Some((i, at)) = pick_virgin_mut(&mut pool.heaps, |h| &mut h.space, len) {
            let _zone = larp_tracy::zone!("buffer heap: use zeroed tail");
            let heap = pool.heaps[i].as_ref()?.heap.clone();
            drop(pool);
            nudge_zeroed_prewarm(device);
            return Some((heap, i, at));
        }
        if pool.refused {
            return None;
        }
    }
    if alloc_prewarm_opt_enabled()
        && let Some(heap) = pop_zeroed_prewarmed_heap()
    {
        let _zone = larp_tracy::zone!("buffer heap: use zeroed reserve");
        nudge_zeroed_prewarm(device);
        let made = Heap { heap: heap.clone(), space: FreeSpace::new_zeroed_with_first_cut(len) };
        let mut pool = pool_lock(Kind::Card);
        let number = match pool.heaps.iter().position(Option::is_none) {
            Some(i) => {
                pool.heaps[i] = Some(made);
                i
            }
            None => {
                pool.heaps.push(Some(made));
                pool.heaps.len() - 1
            }
        };
        return Some((heap, number, 0));
    }
    nudge_zeroed_prewarm(device);
    let _zone = larp_tracy::zone!("buffer heap: zeroed reserve unavailable", "bytes={len}");
    None
}

/// A device-local (`D3D12_HEAP_TYPE_DEFAULT`) zero-initialized UAV buffer
/// placed in an untouched virgin slice of a pre-warmed D3D12-zeroed 128 MiB
/// `Kind::Card` heap (`CreatePlacedResource`, `< 10 us`), replacing synchronous
/// `CreateCommittedResource` stalls in `Host::uav_buffer`.
#[track_caller]
pub(crate) fn uav_buffer_zeroed(
    device: &ID3D12Device,
    pool: crate::hostmem::Pool,
    size: u64,
    state: D3D12_RESOURCE_STATES,
    flags: D3D12_RESOURCE_FLAGS,
) -> Option<ID3D12Resource> {
    let len = size.max(1).next_multiple_of(STEP);
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    };
    place_zeroed_card(device, pool, len, |heap, at, made| {
        // SAFETY: a zeroed heap of ours and an untouched slice.
        unsafe { device.CreatePlacedResource(heap, at, &desc, state, None, made) }
    })
}

/// Creates the caller's resource in a virgin zeroed range, then attaches
/// the same lifetime tracking used by the legacy-layout UAV buffers.
pub(crate) fn place_zeroed_card(
    device: &ID3D12Device,
    pool: crate::hostmem::Pool,
    len: u64,
    create: impl FnOnce(&ID3D12Heap, u64, &mut Option<ID3D12Resource>) -> windows::core::Result<()>,
) -> Option<ID3D12Resource> {
    let (heap, number, at) = take_zeroed_card(device, len)?;
    let mut made: Option<ID3D12Resource> = None;
    let placed = {
        let _zone = larp_tracy::zone!("buffer heap: create zeroed placed buffer", "bytes={len}");
        create(&heap, at, &mut made)
    };
    let Some(buffer) = placed.as_ref().ok().and(made) else {
        give(Kind::Card, number, at, len);
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::warn!(
                error = ?placed.err(),
                bytes = len,
                "a zeroed UAV buffer could not be placed in a heap of ours: committed instead (said once)"
            );
        });
        return None;
    };
    let piece = Box::into_raw(Box::new(Piece {
        methods: &METHODS,
        refs: AtomicU32::new(1),
        pool,
        kind: Kind::Card,
        heap: number,
        at,
        len,
    }));
    // SAFETY: a COM object of ours, its first field its method table.
    let unknown = unsafe { IUnknown::from_raw(piece.cast()) };
    // SAFETY: a plain call on a live buffer.
    if unsafe { buffer.SetPrivateDataInterface(&KEY, &unknown) }.is_err() {
        std::mem::forget(unknown);
        COUNT[2].fetch_add(1, Ordering::Relaxed);
    }
    crate::hostmem::piece(pool, Kind::Card.place(), len);
    COUNT[0].fetch_add(1, Ordering::Relaxed);
    Some(buffer)
}

/// A CPU-mapped `D3D12_HEAP_TYPE_GPU_UPLOAD` buffer placed in a pre-warmed
/// 128 MiB `Kind::GpuUpload` heap (`CreatePlacedResource`, `< 10 us`), replacing
/// synchronous `CreateCommittedResource` stalls in `Host::card_mapped_buffer_as`.
#[track_caller]
pub(crate) fn card_mapped_buffer(
    device: &ID3D12Device,
    pool: crate::hostmem::Pool,
    size: u64,
    uav: bool,
    not_zeroed: bool,
) -> Option<(ID3D12Resource, *mut u8)> {
    let flags = if uav {
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
    } else {
        D3D12_RESOURCE_FLAG_NONE
    };
    let buf = buffer(
        device,
        Kind::GpuUpload,
        pool,
        size,
        D3D12_RESOURCE_STATE_COMMON,
        flags,
    )?;
    let mut data = std::ptr::null_mut();
    // SAFETY: live placed `GPU_UPLOAD` buffer; matches `card_mapped_buffer_as` Map(0, None, ...).
    if unsafe { buf.Map(0, None, Some(&mut data)) }.is_err() || data.is_null() {
        return None;
    }
    let ptr: *mut u8 = data.cast();
    if !not_zeroed && size > 0 {
        // Placed heaps use `CREATE_NOT_ZEROED` and recycle pieces, so zero
        // `[0..size)` on CPU to preserve `CreateCommittedResource` zero-init.
        // SAFETY: `ptr` is a valid persistent mapping of at least `size` bytes.
        unsafe {
            std::ptr::write_bytes(ptr, 0, size as usize);
        }
        #[cfg(target_arch = "x86_64")]
        // SAFETY: flush WC store buffers so zeroes are globally visible to GPU.
        unsafe {
            std::arch::x86_64::_mm_sfence();
        }
    }
    Some((buf, ptr))
}

/// A CPU-mapped write-back L0 shared buffer (`Kind::Shared`) placed in a
/// pre-warmed 128 MiB heap (`CreatePlacedResource`, `< 10 us`), replacing
/// synchronous `CreateCommittedResource` stalls in `Host::shared_buffer`.
#[track_caller]
pub(crate) fn shared_buffer(
    device: &ID3D12Device,
    pool: crate::hostmem::Pool,
    size: u64,
) -> Option<(ID3D12Resource, *mut u8)> {
    let buf = buffer(
        device,
        Kind::Shared,
        pool,
        size,
        D3D12_RESOURCE_STATE_COMMON,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    )?;
    let mut data = std::ptr::null_mut();
    // SAFETY: live placed L0 WB buffer; matches `Host::shared_buffer` `Map(0, None, ...)`.
    if unsafe { buf.Map(0, None, Some(&mut data)) }.is_err() || data.is_null() {
        return None;
    }
    let ptr: *mut u8 = data.cast();
    let zero_len = size.max(1) as usize;
    // Placed heaps use `CREATE_NOT_ZEROED` and recycle pieces, so zero
    // `[0..size.max(1))` on L0 WB RAM to preserve exact committed zero-init.
    // SAFETY: `ptr` is a valid persistent mapping of at least `size.max(1)` bytes.
    unsafe {
        std::ptr::write_bytes(ptr, 0, zero_len);
    }
    Some((buf, ptr))
}

/// A piece of a heap of ours with no buffer placed in it: memory that tiles of a reserved
/// resource are mapped to (`crate::sparse`).
pub(crate) struct Tiles {
    heap: ID3D12Heap,
    number: usize,
    at: u64,
    len: u64,
    kind: Kind,
    pool: crate::hostmem::Pool,
}

// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Tiles {}
// SAFETY: as above.
unsafe impl Sync for Tiles {}

impl Tiles {
    /// The heap it lies in.
    pub(crate) fn heap(&self) -> &ID3D12Heap {
        &self.heap
    }

    /// Its offset in the heap, in bytes (on 64 KiB, a tile's size).
    pub(crate) fn at(&self) -> u64 {
        self.at
    }
}

impl Drop for Tiles {
    fn drop(&mut self) {
        crate::hostmem::piece_back(self.pool, self.kind.place(), self.len);
        put_back(self.kind, self.number, self.at, self.len);
    }
}

/// A piece of `len` bytes (whole 64 KiB tiles, at most the largest piece a buffer is cut from)
/// of a heap of `kind` for `pool`, with no buffer in it; `None` where it is larger or no heap
/// has room and none can be made.
pub(crate) fn tiles(device: &ID3D12Device, kind: Kind, pool: crate::hostmem::Pool, len: u64) -> Option<Tiles> {
    if len == 0 || !len.is_multiple_of(STEP) || len > effective_most(alloc_stall_v2_opt_enabled()) {
        return None;
    }
    let (heap, number, at) = take(device, kind, len)?;
    crate::hostmem::piece(pool, kind.place(), len);
    Some(Tiles { heap, number, at, len, kind, pool })
}

/// For the line of `crate::made`: buffers placed and given back since the
/// start, pieces lost, heaps held, heaps released since the start.
pub(crate) fn counts() -> [u64; 5] {
    let pool_heaps: u64 = POOLS
        .iter()
        .map(|m| m.lock().unwrap_or_else(|e| e.into_inner()).heaps.iter().flatten().count() as u64)
        .sum();
    let warm_heaps: u64 = PREWARM_COUNT
        .iter()
        .map(|c| c.load(Ordering::Relaxed) as u64)
        .sum();
    let zeroed_heaps = ZEROED_PREWARM_COUNT.load(Ordering::Relaxed) as u64;
    [
        COUNT[0].load(Ordering::Relaxed),
        COUNT[1].load(Ordering::Relaxed),
        COUNT[2].load(Ordering::Relaxed),
        pool_heaps + warm_heaps + zeroed_heaps,
        COUNT[3].load(Ordering::Relaxed),
    ]
}

