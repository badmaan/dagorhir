//! The title's barrier groups and the layer's own waits on host lists.
//!
//! The title records its orderings as barrier groups only (`BarrierX`,
//! `crate::list` `barrier_groups`): PC `D3D12_BARRIER_GROUP`s of buffer and
//! texture barriers, the values PC sync, access and layout constants.
//! Each call goes to the host as one `Barrier` call: its buffer
//! entries as global barriers, one per entry with its four values
//! unchanged (those that order nothing on the host, SyncBefore or
//! SyncAfter NONE, are dropped), and its texture entries as texture
//! barriers on the host textures ([`Read::texture`]). A buffer barrier's
//! resource has no host counterpart: a title buffer's bytes are served by
//! whichever host buffer holds their address (its host copy,
//! `crate::shadow`; the graphics heap's one buffer, `crate::heapfeed`; a
//! piece's buffer, `crate::pieces`), so no one host
//! resource stands for it. The layer's own waits become global barriers
//! that name what follows them ([`Wait`]).
//!
//! # Textures
//!
//! A title texture's host texture is in the layout the title's records
//! state, subresource by subresource, at every point of the order in which
//! the lists are submitted. The title makes that true by itself: it creates
//! the texture with its initial layout (the host texture is made in it,
//! `crate::resource` `hosted`, at its first use or at the first barrier
//! that names it, so that none is recorded without it), records a barrier
//! wherever a use needs another layout, and states a list's first use of a
//! texture in a list of its own that it submits ahead.
//! The layer changes no title texture's
//! layout for a use that mirrors a title command (a draw's targets, a
//! table's views, a copy, a clear, a resolve): the title recorded the
//! layout each needs. A host texture named by enhanced barriers is named by
//! no legacy `ResourceBarrier` (the specification allows the two on one
//! texture only through the common state): a legacy transition of the
//! title's is recorded as the texture barrier it stands for
//! ([`title_transition`]), its other legacy barriers of a texture name no
//! resource (`crate::list` `host_barrier`). The layer's own textures (a
//! depth texture's twins, an object at a loaded handle,
//! `crate::resource::HostTexture::rest`) keep legacy states, and an entry
//! of the title's that names one is not passed.
//!
//! An entry is translated by itself, so the layout before one entry is the
//! layout after the entry before it without the layer keeping any
//! ([`side`]):
//! - SHADER_RESOURCE becomes GENERIC_READ, and an access SHADER_RESOURCE
//!   in a read layout also has COPY_SOURCE, its sync COPY: a texture the
//!   title's shaders read is one the layer's copies read too (frame
//!   generation's copies of the upscaler's inputs, a cast view's copy),
//!   with no barrier of the layer's. A list cannot bracket such a read: it
//!   does not know the layout a texture has at its start.
//! - Layout 31, the back buffer handed to the display (state 22), becomes
//!   the common layout with any access: the layer reads the frame from it
//!   there (`crate::host` `present`).
//! - UNORDERED_ACCESS on a depth texture becomes the common layout with
//!   any access. The host gives a depth texture no unordered access: the
//!   shaders write its colour twin (`crate::resource::Twin`), and the
//!   common layout holds the reads and writes of the copies between the
//!   two, which stand at these entries: behind one that enters the layout
//!   the depth texture is copied to the twin, ahead of one that leaves it
//!   the twin to the depth texture ([`Read::twins`]). The entry's sync
//!   and access are also passed as a global barrier, which orders the
//!   twin's writes and reads: the texture barrier does not name the twin.
//! - Everything else, the subresource range and the flags, is the title's.
//!
//! What the layer records of its own on a title texture outside these: at
//! a submission, ahead of or behind its lists (uploads, the copy back of
//! written textures, the capture, the present), bracketed from and to the
//! layout each subresource has there ([`bracket`]), which each list's
//! entries are applied to when the list is submitted
//! (`crate::host::HostList::layouts_submitted`).
//!
//! An indirect record is ordered before its fetch by the title's barriers
//! alone, passed through, wherever they stand on the one host queue, and by
//! its waits for memory values, which need no barrier: the write a queue
//! waits for ends its `ExecuteCommandLists` call
//! (`crate::host::Host::send_groups`), the waiter's list is sent after it,
//! and D3D12 finishes and flushes a call's work at its completion
//! (DirectX-Specs `D3D12EnhancedBarriers.md`). The layer orders only what it
//! writes itself, the clamp's scratch ([`Wait::ClampAfter`]).
//!
//! With diagnostics each call and each wait of the layer's own is a line of
//! the frame dump's ops file, and the diagnostics report counts them.

use windows::Win32::Graphics::Direct3D12::{
    D3D12_BARRIER_GROUP, D3D12_BARRIER_GROUP_0, D3D12_BARRIER_TYPE_BUFFER, D3D12_BARRIER_TYPE_GLOBAL,
    D3D12_BARRIER_TYPE_TEXTURE, D3D12_BUFFER_BARRIER, D3D12_GLOBAL_BARRIER, D3D12_TEXTURE_BARRIER,
    ID3D12GraphicsCommandList, ID3D12GraphicsCommandList7, ID3D12Resource,
};
use windows::core::Interface;

use crate::host::HostList;

/// Fast non-cryptographic hasher for pointer/integer keys in barrier coalescing maps.
#[derive(Default)]
struct BarrierFxHasher(u64);

impl std::hash::Hasher for BarrierFxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517cc1b727220a95);
        }
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517cc1b727220a95);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

type FxHashMap<K, V> = std::collections::HashMap<K, V, std::hash::BuildHasherDefault<BarrierFxHasher>>;

/// Runtime toggle for `snipe-barriers-sparse` legacy UAV/alias barrier dedup
/// (`LARP_BARRIER_SNIPE_OPT`, default ON; `"0"`, `"false"`, `"off"`, `"no"` disable).
#[inline]
pub(crate) const fn barrier_snipe_opt_enabled() -> bool {
    true
}

const FLAG_INIT: u16 = 1 << 0;
const FLAG_NARROW: u16 = 1 << 1;
const FLAG_COALESCE: u16 = 1 << 2;
const FLAG_LOW01_OPT: u16 = 1 << 3;
const FLAG_BARRIER_NARROW_OPT: u16 = 1 << 4;
const FLAG_DESC_BARRIER_OPT: u16 = 1 << 5;
const FLAG_BARRIERS_WATCH_P3_OPT: u16 = 1 << 6;
const FLAG_R293_SPLIT_BARRIER: u16 = 1 << 7;
const FLAG_GPU_TAIL_OPT: u16 = 1 << 8;
const FLAG_BARRIER_BUBBLE_OPT: u16 = 1 << 9;
const FLAG_SCOPED_BARRIERS: u16 = 1 << 10;

/// Consolidated bitmask for all 10 barrier env toggles (bit 0 = initialized).
static BARRIER_FLAGS: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BarrierFlags(u16);

impl BarrierFlags {
    #[inline(always)]
    fn load() -> Self {
        let bits = BARRIER_FLAGS.load(std::sync::atomic::Ordering::Relaxed);
        if bits & FLAG_INIT != 0 {
            Self(bits)
        } else {
            Self(init_barrier_flags())
        }
    }

    #[inline(always)]
    const fn from_bools(
        narrow: bool,
        coalesce: bool,
        low01_opt: bool,
        barrier_narrow_opt: bool,
        desc_barrier_opt: bool,
        barriers_watch_p3_opt: bool,
        r293_split_barrier: bool,
        gpu_tail_opt: bool,
        barrier_bubble_opt: bool,
        scoped_barriers: bool,
    ) -> Self {
        let mut bits = FLAG_INIT;
        if narrow {
            bits |= FLAG_NARROW;
        }
        if coalesce {
            bits |= FLAG_COALESCE;
        }
        if low01_opt {
            bits |= FLAG_LOW01_OPT;
        }
        if barrier_narrow_opt {
            bits |= FLAG_BARRIER_NARROW_OPT;
        }
        if desc_barrier_opt {
            bits |= FLAG_DESC_BARRIER_OPT;
        }
        if barriers_watch_p3_opt {
            bits |= FLAG_BARRIERS_WATCH_P3_OPT;
        }
        if r293_split_barrier {
            bits |= FLAG_R293_SPLIT_BARRIER;
        }
        if gpu_tail_opt {
            bits |= FLAG_GPU_TAIL_OPT;
        }
        if barrier_bubble_opt {
            bits |= FLAG_BARRIER_BUBBLE_OPT;
        }
        if scoped_barriers {
            bits |= FLAG_SCOPED_BARRIERS;
        }
        Self(bits)
    }

    #[inline(always)]
    const fn narrow(self) -> bool {
        self.0 & FLAG_NARROW != 0
    }

    #[inline(always)]
    const fn coalesce(self) -> bool {
        self.0 & FLAG_COALESCE != 0
    }

    #[inline(always)]
    const fn low01_opt(self) -> bool {
        self.0 & FLAG_LOW01_OPT != 0
    }

    #[inline(always)]
    const fn barrier_narrow_opt(self) -> bool {
        self.0 & FLAG_BARRIER_NARROW_OPT != 0
    }

    #[inline(always)]
    const fn desc_barrier_opt(self) -> bool {
        self.0 & FLAG_DESC_BARRIER_OPT != 0
    }

    #[inline(always)]
    const fn barriers_watch_p3_opt(self) -> bool {
        self.0 & FLAG_BARRIERS_WATCH_P3_OPT != 0
    }


    #[inline(always)]
    const fn gpu_tail_opt(self) -> bool {
        self.0 & FLAG_GPU_TAIL_OPT != 0
    }


    #[inline(always)]
    const fn scoped_barriers(self) -> bool {
        self.0 & FLAG_SCOPED_BARRIERS != 0
    }
}

#[inline(always)]
const fn init_barrier_flags() -> u16 {
    BarrierFlags::from_bools(
        false, // narrow (disabled)
        true,  // coalesce
        true,  // low01
        true,  // narrow_opt
        true,  // desc_barrier
        true,  // watch_p3
        false, // r293_split (disabled)
        true,  // gpu_tail
        false, // barrier_bubble (disabled)
        false, // scoped_barriers (disabled)
    )
    .0
}



/// Whether barrier narrowing optimizations are enabled (`LARP_BARRIER_NARROW`,
/// default OFF; set `1`/`true`/`on`/`yes` to opt in for A/B comparison).
#[inline(always)]
pub(crate) fn narrow_enabled() -> bool {
    BarrierFlags::load().narrow()
}

/// Whether R-211 barrier coalescing, redundant read-after-read / UAV barrier
/// elision, and minimal `D3D12_BARRIER_GROUP` packing are enabled
/// (`LARP_BARRIER_COALESCE`, default ON; set to `0` to disable for A/B).
#[inline(always)]
pub(crate) fn coalesce_enabled() -> bool {
    BarrierFlags::load().coalesce()
}

/// Whether low-0.1% barrier allocation/scan/stall optimizations are enabled
/// (`LARP_BARRIER_LOW01_OPT`, default ON; set to `0` to disable for A/B).
#[inline(always)]
pub(crate) fn low01_opt_enabled() -> bool {
    BarrierFlags::load().low01_opt()
}

/// Whether texture `SYNC_ALL` narrowing and composite-sync subsumption are
/// enabled (`LARP_BARRIER_NARROW_OPT`, default ON; set to `0` for A/B).
#[inline(always)]
pub(crate) fn barrier_narrow_opt_enabled() -> bool {
    BarrierFlags::load().barrier_narrow_opt()
}


/// Whether mid-list barrier batching/coalescing, batched `stated_batch` /
/// legacy transition batching, and lock-free `By::Write` descriptor mirror hits
/// are enabled (`LARP_DESC_BARRIER_OPT`, default ON; set `0` for A/B).
#[inline(always)]
pub(crate) fn desc_barrier_opt_enabled() -> bool {
    BarrierFlags::load().desc_barrier_opt()
}


/// Round 3 ETW-driven optimization toggle for `barriers.rs`, `watch.rs`,
/// `regions.rs`, and `pieces.rs` (`LARP_BARRIERS_WATCH_P3_OPT`, default ON;
/// set `0` for A/B comparison).
#[inline(always)]
pub(crate) fn barriers_watch_p3_opt_enabled() -> bool {
    BarrierFlags::load().barriers_watch_p3_opt()
}






/// Whether PR #1303 scoped barrier wins (read-only `ACCESS_NO_ACCESS`
/// substitution in `narrow_global_access` and batched depth-twin
/// `ResourceBarrier` recording) are enabled (`LARP_SCOPED_BARRIERS`, default
/// OFF; set `1`/`true`/`on`/`yes` to opt in).
#[cfg(test)]
#[inline(always)]
pub(crate) fn scoped_barriers_enabled() -> bool {
    BarrierFlags::load().scoped_barriers()
}

// D3D12_BARRIER_SYNC bits.
pub(crate) const SYNC_NONE: u32 = 0;
pub(crate) const SYNC_ALL: u32 = 0x1;
const SYNC_DRAW: u32 = 0x2;
const SYNC_INDEX_INPUT: u32 = 0x4;
const SYNC_VERTEX_SHADING: u32 = 0x8;
const SYNC_PIXEL_SHADING: u32 = 0x10;
const SYNC_DEPTH_STENCIL: u32 = 0x20;
const SYNC_RENDER_TARGET: u32 = 0x40;
pub(crate) const SYNC_COMPUTE_SHADING: u32 = 0x80;
const SYNC_RAYTRACING: u32 = 0x100;
pub(crate) const SYNC_COPY: u32 = 0x200;
const SYNC_RESOLVE: u32 = 0x400;
pub(crate) const SYNC_EXECUTE_INDIRECT: u32 = 0x800;
pub(crate) const SYNC_ALL_SHADING: u32 = 0x1000;
const SYNC_NON_PIXEL_SHADING: u32 = 0x2000;
const SYNC_CLEAR_UAV: u32 = 0x8000;
pub(crate) const SYNC_BUILD_RTAS: u32 = 0x80_0000;
pub(crate) const SYNC_COPY_RTAS: u32 = 0x100_0000;
const SYNC_SPLIT: u32 = 0x8000_0000;
// D3D12_BARRIER_ACCESS bits.
pub(crate) const ACCESS_COMMON: u32 = 0;
const ACCESS_VERTEX_BUFFER: u32 = 0x1;
const ACCESS_CONSTANT_BUFFER: u32 = 0x2;
const ACCESS_INDEX_BUFFER: u32 = 0x4;
const ACCESS_RENDER_TARGET: u32 = 0x8;
pub(crate) const ACCESS_UNORDERED_ACCESS: u32 = 0x10;
const ACCESS_DEPTH_STENCIL_WRITE: u32 = 0x20;
const ACCESS_DEPTH_STENCIL_READ: u32 = 0x40;
pub(crate) const ACCESS_SHADER_RESOURCE: u32 = 0x80;
const ACCESS_STREAM_OUTPUT: u32 = 0x100;
pub(crate) const ACCESS_INDIRECT_ARGUMENT: u32 = 0x200;
pub(crate) const ACCESS_COPY_DEST: u32 = 0x400;
pub(crate) const ACCESS_COPY_SOURCE: u32 = 0x800;
const ACCESS_RESOLVE_DEST: u32 = 0x1000;
const ACCESS_RESOLVE_SOURCE: u32 = 0x2000;
pub(crate) const ACCESS_RTAS_READ: u32 = 0x4000;
pub(crate) const ACCESS_RTAS_WRITE: u32 = 0x8000;
const ACCESS_SHADING_RATE_SOURCE: u32 = 0x1_0000;
const ACCESS_NO_ACCESS: u32 = 0x8000_0000;

/// Access bits that perform writes (excluding `ACCESS_COMMON`, which is also
/// treated as a potential write by [`is_write_access`]).
const WRITE_ACCESS_MASK: u32 = ACCESS_RENDER_TARGET
    | ACCESS_UNORDERED_ACCESS
    | ACCESS_DEPTH_STENCIL_WRITE
    | ACCESS_STREAM_OUTPUT
    | ACCESS_COPY_DEST
    | ACCESS_RESOLVE_DEST
    | ACCESS_RTAS_WRITE;

/// Access bits that are strictly read-only.
const READ_ACCESS_MASK: u32 = ACCESS_VERTEX_BUFFER
    | ACCESS_CONSTANT_BUFFER
    | ACCESS_INDEX_BUFFER
    | ACCESS_DEPTH_STENCIL_READ
    | ACCESS_SHADER_RESOURCE
    | ACCESS_INDIRECT_ARGUMENT
    | ACCESS_COPY_SOURCE
    | ACCESS_RESOLVE_SOURCE
    | ACCESS_RTAS_READ
    | ACCESS_SHADING_RATE_SOURCE;

/// Whether `access` may perform a write (`ACCESS_COMMON` is conservatively a
/// write; `ACCESS_NO_ACCESS` is not).
#[inline]
fn is_write_access(access: u32) -> bool {
    access == ACCESS_COMMON || (access != ACCESS_NO_ACCESS && (access & WRITE_ACCESS_MASK) != 0)
}

/// Whether `access` consists solely of known read-only access bits (never
/// `ACCESS_COMMON`, never `ACCESS_NO_ACCESS`, never any write or unknown bit).
#[inline]
fn is_read_only_access(access: u32) -> bool {
    access != ACCESS_COMMON
        && access != ACCESS_NO_ACCESS
        && (access & WRITE_ACCESS_MASK) == 0
        && (access & READ_ACCESS_MASK) != 0
        && (access & !READ_ACCESS_MASK) == 0
}

/// Legal D3D12 Enhanced Barrier union of two non-split `D3D12_BARRIER_SYNC`
/// masks (`SYNC_ALL` is never combined with other bits; `SYNC_NONE` is the
/// identity).
#[inline]
fn union_sync(a: u32, b: u32) -> u32 {
    if a == SYNC_NONE {
        b
    } else if b == SYNC_NONE {
        a
    } else if (a | b) & SYNC_ALL != 0 {
        SYNC_ALL
    } else {
        a | b
    }
}

/// Legal D3D12 Enhanced Barrier union of two `D3D12_BARRIER_ACCESS` masks
/// (`ACCESS_COMMON` absorbs non-`NO_ACCESS` bits; `ACCESS_NO_ACCESS` is the
/// identity).
#[inline]
fn union_access(a: u32, b: u32) -> u32 {
    if a == ACCESS_NO_ACCESS {
        b
    } else if b == ACCESS_NO_ACCESS {
        a
    } else if a == ACCESS_COMMON || b == ACCESS_COMMON {
        ACCESS_COMMON
    } else {
        a | b
    }
}

/// Aggregate Synchronization Scopes in D3D12EnhancedBarriers.md. Retain
/// aggregate bits so a set of individual stages cannot claim the aggregate.
/// Neither ALL_SHADING nor NON_PIXEL_SHADING includes ray tracing.
#[inline]
fn expand_sync(s: u32) -> u32 {
    let mut out = s;
    if s & SYNC_ALL_SHADING != 0 {
        out |= SYNC_VERTEX_SHADING | SYNC_PIXEL_SHADING | SYNC_COMPUTE_SHADING | SYNC_NON_PIXEL_SHADING;
    }
    if s & SYNC_NON_PIXEL_SHADING != 0 {
        out |= SYNC_VERTEX_SHADING | SYNC_COMPUTE_SHADING;
    }
    if s & SYNC_DRAW != 0 {
        out |= SYNC_INDEX_INPUT
            | SYNC_VERTEX_SHADING
            | SYNC_PIXEL_SHADING
            | SYNC_DEPTH_STENCIL
            | SYNC_RENDER_TARGET;
    }
    out
}

/// Whether valid non-split sync mask `sup` covers every stage in `sub`.
#[inline]
fn sync_covers_opts(sup: u32, sub: u32, expand_composite: bool) -> bool {
    let valid = |s: u32| s != SYNC_NONE && (s & SYNC_SPLIT == 0) && (s == SYNC_ALL || s & SYNC_ALL == 0);
    if !valid(sup) || !valid(sub) {
        return false;
    }
    // Only the covering side needs expansion. If it contains an aggregate
    // it already covers every constituent of that aggregate.
    sup == SYNC_ALL || (sup & sub) == sub || (expand_composite && expand_sync(sup) & sub == sub)
}

/// Whether access mask `sup` covers every access in `sub`.
#[inline]
fn access_covers(sup: u32, sub: u32) -> bool {
    if sub == ACCESS_NO_ACCESS {
        return true;
    }
    if sup == ACCESS_NO_ACCESS {
        return false;
    }
    sup == ACCESS_COMMON || (sub != ACCESS_COMMON && (sup & sub) == sub)
}
/// Buffer / COMMON-layout access bits valid with `SYNC_ALL` without touching
/// RTV, DSV, resolve, or shading-rate caches.
const BUFFER_COMMON_ACCESS: u32 = ACCESS_VERTEX_BUFFER
    | ACCESS_CONSTANT_BUFFER
    | ACCESS_INDEX_BUFFER
    | ACCESS_UNORDERED_ACCESS
    | ACCESS_SHADER_RESOURCE
    | ACCESS_INDIRECT_ARGUMENT
    | ACCESS_COPY_DEST
    | ACCESS_COPY_SOURCE;

// Direct-list buffer consumers, including predication (aliased with
// EXECUTE_INDIRECT / INDIRECT_ARGUMENT in D3D12) and UAV clears.
const BUFFER_COPY_SYNC: u32 = SYNC_DRAW
    | SYNC_ALL_SHADING
    | SYNC_INDEX_INPUT
    | SYNC_EXECUTE_INDIRECT
    | SYNC_CLEAR_UAV
    | SYNC_COPY;
const BUFFER_COPY_RT_SYNC: u32 = SYNC_RAYTRACING
    | SYNC_BUILD_RTAS
    | SYNC_COPY_RTAS
    | windows::Win32::Graphics::Direct3D12::D3D12_BARRIER_SYNC_EMIT_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO.0 as u32;
const BUFFER_COPY_ACCESS: u32 = BUFFER_COMMON_ACCESS | ACCESS_STREAM_OUTPUT;
// D3D12_BARRIER_LAYOUT values; 31 is the console's for a back buffer handed
// to the display.
pub(crate) const LAYOUT_UNDEFINED: u32 = u32::MAX;
pub(crate) const LAYOUT_COMMON: u32 = 0;
const LAYOUT_GENERIC_READ: u32 = 1;
const LAYOUT_RENDER_TARGET: u32 = 2;
pub(crate) const LAYOUT_UNORDERED_ACCESS: u32 = 3;
const LAYOUT_DEPTH_STENCIL_WRITE: u32 = 4;
const LAYOUT_DEPTH_STENCIL_READ: u32 = 5;
const LAYOUT_SHADER_RESOURCE: u32 = 6;
pub(crate) const LAYOUT_COPY_SOURCE: u32 = 7;
pub(crate) const LAYOUT_COPY_DEST: u32 = 8;
const LAYOUT_RESOLVE_SOURCE: u32 = 9;
const LAYOUT_RESOLVE_DEST: u32 = 10;
const LAYOUT_SHADING_RATE_SOURCE: u32 = 11;
const LAYOUT_DIRECT_COMMON: u32 = 18;
const LAYOUT_DIRECT_GENERIC_READ: u32 = 19;
const LAYOUT_DIRECT_UNORDERED_ACCESS: u32 = 20;
const LAYOUT_DIRECT_SHADER_RESOURCE: u32 = 21;
const LAYOUT_DIRECT_COPY_SOURCE: u32 = 22;
const LAYOUT_DIRECT_COPY_DEST: u32 = 23;
const LAYOUT_COMPUTE_COMMON: u32 = 24;
const LAYOUT_COMPUTE_GENERIC_READ: u32 = 25;
const LAYOUT_COMPUTE_UNORDERED_ACCESS: u32 = 26;
const LAYOUT_COMPUTE_SHADER_RESOURCE: u32 = 27;
const LAYOUT_COMPUTE_COPY_SOURCE: u32 = 28;
const LAYOUT_COMPUTE_COPY_DEST: u32 = 29;
const LAYOUT_DISPLAYED: u32 = 31;

/// The sync bits the title's sync mapping gives (`gctx_state_code_to_barrier_sync`
/// 0x144E3A780; the title's global barrier ORs pending ones): ALL,
/// INDEX_INPUT, VERTEX_SHADING, PIXEL_SHADING, DEPTH_STENCIL, RENDER_TARGET,
/// COMPUTE_SHADING, COPY, RESOLVE, EXECUTE_INDIRECT, ALL_SHADING.
const SYNC_IMAGE: u32 = 0x1 | 0x4 | 0x8 | 0x10 | 0x20 | 0x40 | 0x80 | 0x200 | 0x400 | 0x800 | 0x1000;
/// The access bits its access mapping gives (`gctx_state_code_to_barrier_access`
/// 0x144E3A820); NO_ACCESS only alone.
const ACCESS_IMAGE: u32 =
    0x1 | 0x2 | 0x4 | 0x8 | 0x10 | 0x20 | 0x40 | 0x80 | 0x200 | 0x400 | 0x800 | 0x1000 | 0x2000 | 0x10000;

/// The accesses each texture layout allows, for the layouts no other
/// contains (the specification's "Layout Access Compatibility", a direct
/// queue's): COMMON (SHADER_RESOURCE, COPY_DEST, COPY_SOURCE,
/// UNORDERED_ACCESS), GENERIC_READ (SHADER_RESOURCE, COPY_SOURCE,
/// DEPTH_STENCIL_READ, RESOLVE_SOURCE, SHADING_RATE_SOURCE), RENDER_TARGET,
/// DEPTH_STENCIL_WRITE (with DEPTH_STENCIL_READ), RESOLVE_DEST. The other
/// access bits are a buffer's, which has no layout.
const LAYOUTS: [u32; 5] = [0x80 | 0x400 | 0x800 | 0x10, 0x80 | 0x800 | 0x40 | 0x2000 | 0x10000, 0x8, 0x20 | 0x40, 0x1000];

/// The most groups a title call has (its batch holds 256), and records of
/// one kind (1,024).
const MOST_GROUPS: u32 = 256;
const MOST_RECORDS: u32 = 1024;

const GROUP_TEXTURE: u32 = 1;
const GROUP_BUFFER: u32 = 2;

/// `D3D12_BARRIER_GROUP` as the title builds it.
#[repr(C)]
struct Group {
    kind: u32,
    count: u32,
    records: *const u8,
}

/// `D3D12_BUFFER_BARRIER`.
#[repr(C)]
#[derive(Clone, Copy)]
struct BufferRecord {
    sync: [u32; 2],
    access: [u32; 2],
    resource: usize,
    offset: u64,
    size: u64,
}

/// `D3D12_TEXTURE_BARRIER`, with its `D3D12_BARRIER_SUBRESOURCE_RANGE`
/// (first mip, mips, first slice, slices, first plane, planes).
#[repr(C)]
#[derive(Clone, Copy)]
struct TextureRecord {
    sync: [u32; 2],
    access: [u32; 2],
    layout: [u32; 2],
    resource: usize,
    sub: [u32; 6],
    flags: u32,
    _pad: u32,
}
/// A title barrier batch borrows both its groups and their arrays only for
/// the call. Keep all of the records together until the worker consumes
/// them. Reconstruct the pointers only while the owned arrays are live.
enum SavedGroup {
    Textures(Vec<TextureRecord>),
    Buffers(Vec<BufferRecord>),
}

pub(crate) struct SavedGroups(Vec<SavedGroup>);

impl SavedGroups {
    pub(crate) fn capture(count: u32, groups: *const u8, mut hold: impl FnMut(crate::object::This)) -> Option<Self> {
        if groups.is_null() || !(1..=MOST_GROUPS).contains(&count) {
            return None;
        }
        // SAFETY: the title supplies count groups, as for read().
        let groups = unsafe { std::slice::from_raw_parts(groups.cast::<Group>(), count as usize) };
        if groups.iter().any(|g| g.records.is_null() || !(1..=MOST_RECORDS).contains(&g.count)
            || !matches!(g.kind, GROUP_TEXTURE | GROUP_BUFFER))
        {
            return None;
        }
        let mut owned = Vec::with_capacity(groups.len());
        for group in groups {
            let n = group.count as usize;
            if group.kind == GROUP_TEXTURE {
                // SAFETY: this group contains n texture barriers. read()
                // resolves each named texture, so retain it through replay.
                let records = unsafe { std::slice::from_raw_parts(group.records.cast::<TextureRecord>(), n) };
                for r in records {
                    hold(r.resource as crate::object::This);
                }
                owned.push(SavedGroup::Textures(records.to_vec()));
            } else {
                // SAFETY: n buffer barriers. read() uses resource only as
                // a coalescing key, never as a live object.
                let records = unsafe { std::slice::from_raw_parts(group.records.cast::<BufferRecord>(), n) };
                owned.push(SavedGroup::Buffers(records.to_vec()));
            }
        }
        Some(Self(owned))
    }

    pub(crate) fn record(self, list: &HostList) {
        let mut groups = self.0.iter().map(|g| match g {
            SavedGroup::Textures(v) => Group { kind: GROUP_TEXTURE, count: v.len() as u32, records: v.as_ptr().cast() },
            SavedGroup::Buffers(v) => Group { kind: GROUP_BUFFER, count: v.len() as u32, records: v.as_ptr().cast() },
        });
        if self.0.len() == 1 {
            let group = groups.next().unwrap();
            title_groups(list, 1, std::ptr::from_ref(&group).cast());
        } else {
            let batch: Vec<_> = groups.collect();
            title_groups(list, batch.len() as u32, batch.as_ptr().cast());
        }
    }
}

/// A texture barrier's first mip level when it names every subresource.
const ALL_SUBRESOURCES: u32 = u32::MAX;
const _: () = assert!(size_of::<Group>() == 16);
const _: () = assert!(size_of::<BufferRecord>() == 40);
const _: () = assert!(size_of::<TextureRecord>() == 64);
const _: () = assert!(size_of::<Global>() == size_of::<D3D12_GLOBAL_BARRIER>());
const _: () = assert!(size_of::<Buffer>() == size_of::<D3D12_BUFFER_BARRIER>());
const _: () = assert!(size_of::<Texture>() == size_of::<D3D12_TEXTURE_BARRIER>());
const _: () = assert!(size_of::<Texture>() == size_of::<TextureRecord>());

/// A buffer barrier on a host buffer (`D3D12_BUFFER_BARRIER`'s layout):
/// sync and access before and after, the buffer pointer, offset, and size.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Buffer {
    pub(crate) sync: [u32; 2],
    pub(crate) access: [u32; 2],
    resource: *mut core::ffi::c_void,
    pub(crate) offset: u64,
    pub(crate) size: u64,
}

/// A texture barrier on a host texture (`D3D12_TEXTURE_BARRIER`'s layout):
/// sync, access and layout before and after, the texture (borrowed: whoever
/// records the barrier holds it), the subresource range (an index with no
/// mip count, all of them for `u32::MAX`; or first mip, mips, first slice,
/// slices, first plane, planes) and the flags (1: discard).
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Texture {
    pub(crate) sync: [u32; 2],
    pub(crate) access: [u32; 2],
    pub(crate) layout: [u32; 2],
    resource: *mut core::ffi::c_void,
    pub(crate) sub: [u32; 6],
    flags: u32,
}

/// Every subresource of a texture, as a barrier's range.
pub(crate) const WHOLE: [u32; 6] = [ALL_SUBRESOURCES, 0, 0, 0, 0, 0];

/// The title layouts in which the title writes a texture (target,
/// unordered access, depth write, copy and resolve destination, the direct
/// queue's of these): a list whose entry takes a texture to one names it
/// as written for the order between the host queues
/// (`crate::host::HostList::stated`).
fn written_layout(layout: u32) -> bool {
    matches!(layout, 2 | 3 | 4 | 8 | 10 | 20 | 23)
}

/// Whether `layout` is an unordered-access texture layout (either
/// queue-agnostic `LAYOUT_UNORDERED_ACCESS` = 3 or
/// `LAYOUT_DIRECT_UNORDERED_ACCESS` = 20).
#[inline(always)]
fn is_uav_layout(layout: u32) -> bool {
    matches!(layout, LAYOUT_UNORDERED_ACCESS | LAYOUT_DIRECT_UNORDERED_ACCESS)
}

/// One side of a title texture entry on the host: the layout, access and
/// sync of the title's `(layout, access, sync)` (the module's notes say why
/// each). `depth_unordered`: the texture is a depth texture the title also
/// asks unordered access for.
fn side(layout: u32, access: u32, sync: u32, depth_unordered: bool) -> (u32, u32, u32) {
    let (layout, access, sync) = side_as_given(layout, access, sync, depth_unordered);
    // The enhanced barriers' rules: NONE goes with no access only, and ALL
    // stands alone. A title scope that breaks them is widened to ALL (as
    // larpcity/larp #2389): the driver is never handed an invalid pair.
    let sync = if sync & SYNC_ALL != 0 || (sync == SYNC_NONE && access != ACCESS_NO_ACCESS) { SYNC_ALL } else { sync };
    (layout, access, sync)
}

fn side_as_given(layout: u32, access: u32, sync: u32, depth_unordered: bool) -> (u32, u32, u32) {
    // (ALL names every stage: no other bit goes with it. NONE goes with no
    // access.)
    let with_copy = |sync: u32| if sync & SYNC_ALL != 0 || sync == SYNC_NONE { sync } else { sync | SYNC_COPY };
    if depth_unordered && is_uav_layout(layout) {
        return if access == ACCESS_NO_ACCESS {
            (LAYOUT_COMMON, access, sync)
        } else {
            (LAYOUT_COMMON, ACCESS_COMMON, with_copy(sync))
        };
    }
    match layout {
        LAYOUT_DISPLAYED => (LAYOUT_COMMON, ACCESS_COMMON, SYNC_ALL),
        LAYOUT_SHADER_RESOURCE => {
            if barrier_narrow_opt_enabled() && access == ACCESS_COMMON && (sync & SYNC_ALL) != 0 {
                // `LAYOUT_SHADER_RESOURCE` only permits shader-resource reads;
                // narrowing before rewriting to `LAYOUT_GENERIC_READ` preserves
                // exact sync/access (plus `COPY_SOURCE` for the layer's own
                // copy-reads) and keeps the barrier eligible for split-hoisting.
                (LAYOUT_GENERIC_READ, ACCESS_SHADER_RESOURCE | ACCESS_COPY_SOURCE, SYNC_ALL_SHADING | SYNC_COPY)
            } else if access != ACCESS_NO_ACCESS && access & ACCESS_SHADER_RESOURCE != 0 {
                (LAYOUT_GENERIC_READ, access | ACCESS_COPY_SOURCE, with_copy(sync))
            } else {
                (LAYOUT_GENERIC_READ, access, sync)
            }
        }
        LAYOUT_GENERIC_READ | LAYOUT_DIRECT_GENERIC_READ => {
            if access != ACCESS_NO_ACCESS && access & ACCESS_SHADER_RESOURCE != 0 {
                (layout, access | ACCESS_COPY_SOURCE, with_copy(sync))
            } else {
                (layout, access, sync)
            }
        }
        _ => (layout, access, sync),
    }
}

/// The layout a title texture's host texture is made in for the layout the
/// title creates it with ([`side`]'s; a texture the title creates in no
/// layout, a member of its alias pool, in the common one: the first
/// barrier that names it leaves UNDEFINED, which any layout may be left
/// as).
pub(crate) fn made_in(layout: u32, depth_unordered: bool) -> u32 {
    match side(layout, ACCESS_COMMON, SYNC_ALL, depth_unordered).0 {
        LAYOUT_UNDEFINED => LAYOUT_COMMON,
        layout => layout,
    }
}

/// A legacy resource state the title creates a texture in, as the layout
/// the enhanced barriers specification gives a texture created in it.
pub(crate) fn state_layout(state: u32) -> u32 {
    match crate::host::texture_state(state) {
        0 => LAYOUT_COMMON,
        0x4 => LAYOUT_RENDER_TARGET,
        0x8 => LAYOUT_UNORDERED_ACCESS,
        0x10 => LAYOUT_DEPTH_STENCIL_WRITE,
        0x20 => LAYOUT_DEPTH_STENCIL_READ,
        0x40 | 0x80 | 0xc0 => LAYOUT_SHADER_RESOURCE,
        0x400 => LAYOUT_COPY_DEST,
        0x800 => LAYOUT_COPY_SOURCE,
        0x1000 => LAYOUT_RESOLVE_DEST,
        0x2000 => LAYOUT_RESOLVE_SOURCE,
        0x100_0000 => LAYOUT_SHADING_RATE_SOURCE,
        // Several read states together: with the depth read, the direct
        // queue's (every host queue is one), which holds it.
        state if state & 0x20 != 0 => LAYOUT_DIRECT_GENERIC_READ,
        _ => LAYOUT_GENERIC_READ,
    }
}

/// Whether a texture in host layout `layout` may be used with `access`
/// (one of COPY_SOURCE, COPY_DEST, SHADER_RESOURCE) with no change of
/// layout, by the specification's table of the accesses each layout is
/// compatible with.
pub(crate) fn holds(layout: u32, access: u32) -> bool {
    match access {
        ACCESS_SHADER_RESOURCE => matches!(layout, 0 | 1 | 6 | 18 | 19 | 21),
        ACCESS_COPY_SOURCE => matches!(layout, 0 | 1 | 7 | 18 | 19 | 22),
        ACCESS_COPY_DEST => matches!(layout, 0 | 8 | 18 | 23),
        _ => false,
    }
}

/// The texture barriers that take host texture `texture` of a title
/// texture, at a submission (ahead of or behind its lists: the layouts it
/// has are those of the lists submitted, `HostTexture::layouts`), to a
/// layout in which a list of the layer's may use it with `access`
/// ([`ACCESS_COPY_SOURCE`], [`ACCESS_COPY_DEST`] or, for a shader of the
/// layer's that reads it, [`ACCESS_SHADER_RESOURCE`]), and those that take
/// it back: none for a subresource whose layout holds the access. One in
/// no layout (the title's last barrier left it UNDEFINED) is taken from
/// and back to UNDEFINED with no access, as the specification asks.
pub(crate) fn bracket(texture: &crate::resource::HostTexture, access: u32) -> (Vec<Texture>, Vec<Texture>) {
    let mut there = Vec::new();
    let mut back = Vec::new();
    for (sub, layout) in texture.layouts() {
        if holds(layout, access) {
            continue;
        }
        let [to, from] = around(&texture.texture, sub, layout, access);
        there.push(to);
        back.push(from);
    }
    #[cfg(feature = "diagnostics")]
    stats::add(stats::BRACKETS, there.len() as u64);
    (there, back)
}

/// Narrow `(sync, access)` pair derived from a known host `D3D12_BARRIER_LAYOUT`.
/// Every returned `(sync, access)` pair is valid in D3D12 Enhanced Barriers for
/// any texture legally in `layout` regardless of optional resource flags.
fn layout_sync_access(layout: u32) -> (u32, u32) {
    match layout {
        LAYOUT_UNDEFINED => (SYNC_NONE, ACCESS_NO_ACCESS),
        LAYOUT_COMMON | LAYOUT_DIRECT_COMMON => (SYNC_ALL_SHADING | SYNC_COPY | SYNC_CLEAR_UAV, ACCESS_COMMON),
        LAYOUT_COMPUTE_COMMON => (SYNC_COMPUTE_SHADING | SYNC_COPY | SYNC_CLEAR_UAV, ACCESS_COMMON),
        LAYOUT_GENERIC_READ | LAYOUT_DIRECT_GENERIC_READ => {
            (SYNC_ALL_SHADING | SYNC_COPY | SYNC_DEPTH_STENCIL | SYNC_RESOLVE, ACCESS_COMMON)
        }
        LAYOUT_COMPUTE_GENERIC_READ => (SYNC_COMPUTE_SHADING | SYNC_COPY, ACCESS_COMMON),
        LAYOUT_RENDER_TARGET => (SYNC_RENDER_TARGET, ACCESS_RENDER_TARGET),
        LAYOUT_UNORDERED_ACCESS | LAYOUT_DIRECT_UNORDERED_ACCESS => {
            (SYNC_ALL_SHADING | SYNC_CLEAR_UAV, ACCESS_UNORDERED_ACCESS)
        }
        LAYOUT_COMPUTE_UNORDERED_ACCESS => (SYNC_COMPUTE_SHADING | SYNC_CLEAR_UAV, ACCESS_UNORDERED_ACCESS),
        LAYOUT_DEPTH_STENCIL_WRITE => (SYNC_DEPTH_STENCIL, ACCESS_DEPTH_STENCIL_WRITE | ACCESS_DEPTH_STENCIL_READ),
        LAYOUT_DEPTH_STENCIL_READ => (SYNC_DEPTH_STENCIL, ACCESS_DEPTH_STENCIL_READ),
        LAYOUT_SHADER_RESOURCE | LAYOUT_DIRECT_SHADER_RESOURCE => (SYNC_ALL_SHADING, ACCESS_SHADER_RESOURCE),
        LAYOUT_COMPUTE_SHADER_RESOURCE => (SYNC_COMPUTE_SHADING, ACCESS_SHADER_RESOURCE),
        LAYOUT_COPY_SOURCE | LAYOUT_DIRECT_COPY_SOURCE | LAYOUT_COMPUTE_COPY_SOURCE => (SYNC_COPY, ACCESS_COPY_SOURCE),
        LAYOUT_COPY_DEST | LAYOUT_DIRECT_COPY_DEST | LAYOUT_COMPUTE_COPY_DEST => (SYNC_COPY, ACCESS_COPY_DEST),
        LAYOUT_RESOLVE_SOURCE => (SYNC_RESOLVE, ACCESS_RESOLVE_SOURCE),
        LAYOUT_RESOLVE_DEST => (SYNC_RESOLVE, ACCESS_RESOLVE_DEST),
        LAYOUT_SHADING_RATE_SOURCE => (SYNC_PIXEL_SHADING, ACCESS_SHADING_RATE_SOURCE),
        _ => (SYNC_ALL, ACCESS_COMMON),
    }
}

fn around_raw(resource: *mut core::ffi::c_void, sub: [u32; 6], layout: u32, access: u32, narrow: bool) -> [Texture; 2] {
    let (to, used) = match access {
        ACCESS_COPY_DEST => (LAYOUT_COPY_DEST, SYNC_COPY),
        ACCESS_SHADER_RESOURCE => (LAYOUT_SHADER_RESOURCE, SYNC_ALL_SHADING),
        _ => (LAYOUT_COPY_SOURCE, SYNC_COPY),
    };
    // (UNDEFINED holds no access, and is left and entered with no sync.)
    let (sync, held) = if narrow {
        layout_sync_access(layout)
    } else if layout == LAYOUT_UNDEFINED {
        (SYNC_NONE, ACCESS_NO_ACCESS)
    } else {
        (SYNC_ALL, ACCESS_COMMON)
    };
    [
        Texture { sync: [sync, used], access: [held, access], layout: [layout, to], resource, sub, flags: 0 },
        Texture { sync: [used, sync], access: [access, held], layout: [to, layout], resource, sub, flags: 0 },
    ]
}

/// The two barriers that take the subresources `sub` of `texture` from
/// `layout` to the layout of `access` ([`ACCESS_COPY_SOURCE`],
/// [`ACCESS_COPY_DEST`] or [`ACCESS_SHADER_RESOURCE`]) and back.
pub(crate) fn around(texture: &ID3D12Resource, sub: [u32; 6], layout: u32, access: u32) -> [Texture; 2] {
    use windows::core::Interface;
    around_raw(texture.as_raw(), sub, layout, access, narrow_enabled())
}

/// Diagnostics (the pass recorder's and the capture's copies inside a
/// title list): the two barriers around a copy out of the first
/// subresource of title texture `texture` where a command of the title's
/// in the list just used it with legacy state `last`
/// (`crate::host::HostList::last_use`), by the layout that use needs: a
/// target's, an unordered access view's, a written depth plane's. None
/// where the layout holds the copy's read: any use that reads the texture
/// through a shader's view ([`side`]), and unordered access to a depth
/// texture, which is its twin's. (Not told apart: a depth view that
/// writes the stencil plane alone, which has the depth plane in a read
/// layout; a depth view that writes no plane and is not sampled, whose
/// layout, DEPTH_STENCIL_READ, does not hold the copy's read.)
#[cfg(feature = "diagnostics")]
pub(crate) fn read_first(texture: &ID3D12Resource, last: u32, depth: bool) -> Option<[Texture; 2]> {
    let layout = match last {
        0x4 => LAYOUT_RENDER_TARGET,
        0x8 if !depth => LAYOUT_UNORDERED_ACCESS,
        0x10 => LAYOUT_DEPTH_STENCIL_WRITE,
        _ => return None,
    };
    Some(around(texture, [0, 0, 0, 0, 0, 0], layout, ACCESS_COPY_SOURCE))
}

/// One `Barrier` call of the texture barriers `barriers` into `list`, a
/// list of the layer's own (nothing for none).
pub(crate) fn record_textures(list: &ID3D12GraphicsCommandList, barriers: &[Texture]) {
    if barriers.is_empty() {
        return;
    }
    match list.cast::<ID3D12GraphicsCommandList7>() {
        Ok(list7) => record(&list7, &[], barriers),
        Err(e) => crate::host::fail(format_args!("a host list is no ID3D12GraphicsCommandList7 ({e})")),
    }
}

/// One `Barrier` call of the texture barriers `barriers` directly on a cached
/// `ID3D12GraphicsCommandList7` (avoiding per-call COM `QueryInterface`).
#[inline]
pub(crate) fn record_textures_list7(list7: &ID3D12GraphicsCommandList7, barriers: &[Texture]) {
    if barriers.is_empty() {
        return;
    }
    record(list7, &[], barriers);
}

fn depth_written_raw(resource: *mut core::ffi::c_void, narrow: bool) -> [Texture; 2] {
    let (common, write) = (LAYOUT_COMMON, LAYOUT_DEPTH_STENCIL_WRITE);
    if narrow {
        // Entry follows `record_twin_copy` (which wrote the stencil plane in
        // COMMON via CopyTextureRegion); exit returns to COMMON right before the
        // title's own barrier leaving UNORDERED_ACCESS.
        [
            Texture {
                sync: [SYNC_COPY, SYNC_DEPTH_STENCIL],
                access: [ACCESS_COPY_DEST, ACCESS_DEPTH_STENCIL_WRITE],
                layout: [common, write],
                resource,
                sub: WHOLE,
                flags: 0,
            },
            Texture {
                sync: [SYNC_DEPTH_STENCIL, SYNC_ALL_SHADING | SYNC_COPY | SYNC_DEPTH_STENCIL],
                access: [ACCESS_DEPTH_STENCIL_WRITE, ACCESS_COMMON],
                layout: [write, common],
                resource,
                sub: WHOLE,
                flags: 0,
            },
        ]
    } else {
        [
            Texture {
                sync: [SYNC_ALL, SYNC_DEPTH_STENCIL],
                access: [ACCESS_COMMON, ACCESS_DEPTH_STENCIL_WRITE],
                layout: [common, write],
                resource,
                sub: WHOLE,
                flags: 0,
            },
            Texture {
                sync: [SYNC_DEPTH_STENCIL, SYNC_ALL],
                access: [ACCESS_DEPTH_STENCIL_WRITE, ACCESS_COMMON],
                layout: [write, common],
                resource,
                sub: WHOLE,
                flags: 0,
            },
        ]
    }
}

/// The barriers that take the whole of a depth texture from the common
/// layout to DEPTH_STENCIL_WRITE and back: around the pass that draws a
/// depth plane's twin into the plane (`crate::host::HostList::twin_out`),
/// where an entry takes the whole texture out of UNORDERED_ACCESS.
pub(crate) fn depth_written(texture: &crate::resource::HostTexture) -> [Texture; 2] {
    use windows::core::Interface;
    depth_written_raw(texture.texture.as_raw(), narrow_enabled())
}

/// A global barrier: sync before and after, access before and after
/// (`D3D12_GLOBAL_BARRIER`'s layout).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Global {
    pub(crate) sync: [u32; 2],
    pub(crate) access: [u32; 2],
}

/// What a group of an unknown type or an entry with a value outside the
/// title's mappings becomes: everything before, everything after.
pub(crate) const FULL: Global = Global { sync: [SYNC_ALL, SYNC_ALL], access: [ACCESS_COMMON, ACCESS_COMMON] };

impl Global {
    /// Whether what follows it reads indirect arguments behind it: SyncAfter
    /// covers execute-indirect and AccessAfter names indirect arguments or
    /// any access (the test vkd3d-proton makes,
    /// `d3d12_barrier_invalidates_indirect_arguments`).
    pub(crate) fn orders_indirect(&self) -> bool {
        self.sync[1] & (SYNC_ALL | SYNC_EXECUTE_INDIRECT) != 0
            && (self.access[1] == ACCESS_COMMON || self.access[1] & ACCESS_INDIRECT_ARGUMENT != 0)
    }

    /// Whether D3D12 takes its access pair in a global barrier. A global
    /// barrier changes no texture's layout, so it "may not be used in
    /// transitions that otherwise would require a layout change"
    /// (Microsoft's D3D12EnhancedBarriers.md, "Global Barriers"; the debug
    /// layer's id 1331, and the list does not close): the accesses a
    /// texture can be given, before and after together, must be ones a
    /// single layout allows ([`LAYOUTS`]; that this is the runtime's test
    /// is read from its two refusals, DEPTH_STENCIL_WRITE to
    /// SHADER_RESOURCE and the rule for COMMON, not from the
    /// specification). Any access before (COMMON) goes with any after
    /// alone, and NO_ACCESS is no global barrier's.
    pub(crate) fn global_takes(&self) -> bool {
        let [before, after] = self.access;
        if before == ACCESS_NO_ACCESS || after == ACCESS_NO_ACCESS {
            return false;
        }
        if before == ACCESS_COMMON {
            return after == ACCESS_COMMON;
        }
        if after == ACCESS_COMMON {
            // `AccessAfter = COMMON` on a global barrier is rejected by D3D12
            // (id 1331: "would require a layout transition") whenever
            // `AccessBefore` carries a texture access bit outside `LAYOUT_COMMON`
            // (`LAYOUTS[0]`), such as `DEPTH_STENCIL_WRITE` or `RENDER_TARGET`.
            let textures = before & LAYOUTS.iter().fold(0, |all, l| all | l);
            return textures & !LAYOUTS[0] == 0;
        }
        let textures = (before | after) & LAYOUTS.iter().fold(0, |all, l| all | l);
        LAYOUTS.iter().any(|layout| textures & !layout == 0)
    }

    /// Whether its values are in the image of the title's mappings.
    fn known(&self) -> bool {
        let access = |a: u32| a == ACCESS_NO_ACCESS || a & !ACCESS_IMAGE == 0;
        self.sync.iter().all(|&s| s & !SYNC_IMAGE == 0) && self.access.iter().all(|&a| access(a))
    }

    #[cfg(feature = "diagnostics")]
    pub(crate) fn text(&self) -> String {
        format!(
            "sync {}>{} access {}>{}",
            sync_name(self.sync[0]),
            sync_name(self.sync[1]),
            access_name(self.access[0]),
            access_name(self.access[1])
        )
    }
}

#[cfg(feature = "diagnostics")]
const SYNC_NAMES: [(u32, &str); 19] = [
    (0x1, "ALL"),
    (0x2, "DRAW"),
    (0x4, "INDEX_INPUT"),
    (0x8, "VERTEX_SHADING"),
    (0x10, "PIXEL_SHADING"),
    (0x20, "DEPTH_STENCIL"),
    (0x40, "RENDER_TARGET"),
    (0x80, "COMPUTE_SHADING"),
    (0x100, "RAYTRACING"),
    (0x200, "COPY"),
    (0x400, "RESOLVE"),
    (0x800, "EXECUTE_INDIRECT"),
    (0x1000, "ALL_SHADING"),
    (0x2000, "NON_PIXEL_SHADING"),
    (0x4000, "EMIT_RTAS_POSTBUILD_INFO"),
    (0x8000, "CLEAR_UAV"),
    (0x80_0000, "BUILD_RTAS"),
    (0x100_0000, "COPY_RTAS"),
    (0x8000_0000, "SPLIT"),
];

#[cfg(feature = "diagnostics")]
const ACCESS_NAMES: [(u32, &str); 18] = [
    (0x1, "VERTEX_BUFFER"),
    (0x2, "CONSTANT_BUFFER"),
    (0x4, "INDEX_BUFFER"),
    (0x8, "RENDER_TARGET"),
    (0x10, "UNORDERED_ACCESS"),
    (0x20, "DEPTH_STENCIL_WRITE"),
    (0x40, "DEPTH_STENCIL_READ"),
    (0x80, "SHADER_RESOURCE"),
    (0x100, "STREAM_OUTPUT"),
    (0x200, "INDIRECT_ARGUMENT"),
    (0x400, "COPY_DEST"),
    (0x800, "COPY_SOURCE"),
    (0x1000, "RESOLVE_DEST"),
    (0x2000, "RESOLVE_SOURCE"),
    (0x4000, "RTAS_READ"),
    (0x8000, "RTAS_WRITE"),
    (0x1_0000, "SHADING_RATE_SOURCE"),
    (0x8000_0000, "NO_ACCESS"),
];

/// The names of the bits of `value`, joined by `|`; bits without a name in
/// hex; `zero` for none.
#[cfg(feature = "diagnostics")]
fn bit_names(value: u32, names: &[(u32, &str)], zero: &str) -> String {
    if value == 0 {
        return zero.to_owned();
    }
    let mut text = String::new();
    let mut left = value;
    for &(bit, name) in names {
        if value & bit != 0 {
            if !text.is_empty() {
                text.push('|');
            }
            text.push_str(name);
            left &= !bit;
        }
    }
    if left != 0 {
        if !text.is_empty() {
            text.push('|');
        }
        text.push_str(&format!("{left:#x}"));
    }
    text
}

#[cfg(feature = "diagnostics")]
fn sync_name(sync: u32) -> String {
    bit_names(sync, &SYNC_NAMES, "NONE")
}

#[cfg(feature = "diagnostics")]
fn access_name(access: u32) -> String {
    bit_names(access, &ACCESS_NAMES, "COMMON")
}

#[cfg(feature = "diagnostics")]
fn layout_name(layout: u32) -> String {
    if layout == u32::MAX { "UNDEFINED".to_owned() } else { layout.to_string() }
}

/// What a title call states, read.
#[derive(Default)]
pub(crate) struct Read {
    /// Entries kept, as global barriers, in the title's order.
    pub(crate) kept: Vec<Global>,
    /// Entries dropped: SyncBefore NONE; SyncAfter NONE (SyncBefore not).
    pub(crate) dropped: [u32; 2],
    /// Whether a kept entry orders execute-indirect after it
    /// ([`Global::orders_indirect`]).
    pub(crate) orders_indirect: bool,
    /// Kept entries given the clamp's read ([`Read::widen`]).
    widened: u32,
    /// Kept entries given any access ([`Read::host_access`]).
    any_access: u32,
    /// Per-resource buffer barriers seen in the current `read()` call when
    /// `LARP_BARRIER_COALESCE` is enabled: `(resource, offset, size, global, kept_idx)`.
    /// Used to coalesce duplicate/back-to-back buffer barriers on the same
    /// resource+range inside one title call.
    seen_buffers: Vec<(usize, u64, u64, Global, usize)>,
    /// Capacity-retained O(1) index over `seen_buffers` activated lazily when a
    /// batch exceeds `LINEAR_SCAN_THRESHOLD` buffer entries (`LARP_BARRIER_LOW01_OPT`).
    seen_buffers_map: FxHashMap<(usize, u64, u64), (Global, usize)>,
    /// The call's texture entries as barriers on the host textures, in the
    /// title's order ([`Read::texture`]), and the host textures they
    /// borrow.
    textures: Vec<Texture>,
    copies: Vec<std::sync::Arc<crate::resource::HostTexture>>,
    /// Capacity-retained O(1) index over `copies` (`Arc::as_ptr(&copy) as usize -> idx`)
    /// activated lazily when a batch exceeds `LINEAR_SCAN_THRESHOLD` unique textures
    /// (`LARP_BARRIER_LOW01_OPT`).
    copy_index: FxHashMap<usize, usize>,
    /// What each of `textures` says of its texture to the list
    /// (`crate::host::HostList::stated`): its place in `copies`, and
    /// whether the entry goes to a layout the title writes it in.
    says: Vec<(usize, bool)>,
    /// The entries that take a depth texture with a colour twin into
    /// UNORDERED_ACCESS (true) or out of it: the texture's place in
    /// `copies`, its twin, the entry's subresource range, and the entry's
    /// index in `textures`. The twin is given what the depth texture holds
    /// behind the first kind, the depth texture what the twin holds ahead of
    /// the second (not where the other layout is UNDEFINED or DISCARD: nothing
    /// is held).
    twins: Vec<(bool, usize, std::sync::Arc<crate::resource::Twin>, [u32; 6], usize)>,
    /// Scratch buffers for [`Read::elide_dead_twins`] (retained across calls
    /// to avoid per-barrier heap allocations).
    twin_meta: Vec<(bool, usize, [u32; 6], usize)>,
    twin_barriers: Vec<(usize, [u32; 2], [u32; 6], u32)>,
    twin_keep: Vec<bool>,
    /// Texture entries whose texture has no host texture (the host refused
    /// it): not passed.
    refused: u32,
    /// Diagnostics: what the call's texture entries that name a whole
    /// texture state of its layout, one entry a texture in the title's
    /// order: the resource and the layout its last entry goes to; and the
    /// textures of the entries that name a range ([`stated`]).
    #[cfg(feature = "diagnostics")]
    told: Vec<(usize, u32)>,
    #[cfg(feature = "diagnostics")]
    ranged_named: Vec<usize>,
}

/// The groups of a title call `(count, groups)`, read into `read` (emptied
/// first). A group of an unknown type or with a record count outside
/// 1..=1024, a call of more than 256 groups, and an entry with a value
/// outside the title's mappings, become [`FULL`] (counted).
pub(crate) fn read(count: u32, groups: *const u8, read: &mut Read) {
    let flags = BarrierFlags::load();
    let gpu_tail_opt = flags.gpu_tail_opt();
    read.kept.clear();
    read.dropped = [0; 2];
    read.orders_indirect = false;
    read.widened = 0;
    read.any_access = 0;
    read.seen_buffers.clear();
    if !gpu_tail_opt || !read.seen_buffers_map.is_empty() {
        read.seen_buffers_map.clear();
    }
    read.textures.clear();
    read.copies.clear();
    if !gpu_tail_opt || !read.copy_index.is_empty() {
        read.copy_index.clear();
    }
    read.says.clear();
    read.twins.clear();
    read.refused = 0;
    #[cfg(feature = "diagnostics")]
    {
        read.told.clear();
        read.ranged_named.clear();
    }
    if groups.is_null() || count > MOST_GROUPS {
        #[cfg(feature = "diagnostics")]
        stats::add(stats::UNKNOWN_GROUPS, 1);
        read.keep(FULL);
    } else {
        // SAFETY: the title passes `count` groups.
        let groups = unsafe { std::slice::from_raw_parts(groups.cast::<Group>(), count as usize) };
        let coalesce = flags.coalesce();
        let low01_opt = flags.low01_opt();
        #[cfg(feature = "diagnostics")]
        let mut pairs = stats::PAIRS.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(feature = "diagnostics")]
        let pairs = pairs.get_or_insert_with(Default::default);
        #[cfg(feature = "diagnostics")]
        let mut objects = stats::OBJECTS.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(feature = "diagnostics")]
        let objects = objects.get_or_insert_with(Default::default);
        for group in groups {
            if group.records.is_null() || group.count == 0 || group.count > MOST_RECORDS {
                #[cfg(feature = "diagnostics")]
                stats::add(stats::UNKNOWN_GROUPS, 1);
                read.keep(FULL);
                continue;
            }
            match group.kind {
                GROUP_BUFFER => {
                    // SAFETY: the group holds `count` buffer barriers.
                    let records = unsafe {
                        std::slice::from_raw_parts(group.records.cast::<BufferRecord>(), group.count as usize)
                    };
                    #[cfg(feature = "diagnostics")]
                    stats::add(stats::BUFFER_ENTRIES, u64::from(group.count));
                    for r in records {
                        // As in `side`: ALL alone, NONE with no access.
                        let valid = |k: usize| {
                            let (sync, access) = (r.sync[k], r.access[k]);
                            if sync & SYNC_ALL != 0 || (sync == SYNC_NONE && access != ACCESS_NO_ACCESS) { SYNC_ALL } else { sync }
                        };
                        let g = Global { sync: [valid(0), valid(1)], access: r.access };
                        #[cfg(feature = "diagnostics")]
                        {
                            *pairs.entry(g).or_insert(0) += 1;
                            *objects.entry(r.resource).or_insert(0) += 1;
                        }
                        if coalesce {
                            read.take_buffer_with(r.resource, r.offset, r.size, g, low01_opt);
                        } else {
                            read.take(g);
                        }
                    }
                }
                GROUP_TEXTURE => {
                    // SAFETY: the group holds `count` texture barriers.
                    let records = unsafe {
                        std::slice::from_raw_parts(group.records.cast::<TextureRecord>(), group.count as usize)
                    };
                    #[cfg(feature = "diagnostics")]
                    stats::add(stats::TEXTURE_ENTRIES, u64::from(group.count));
                    let hiz_opt = crate::list::hiz_opt_enabled();
                    for r in records {
                        #[cfg(feature = "diagnostics")]
                        {
                            *pairs.entry(Global { sync: r.sync, access: r.access }).or_insert(0) += 1;
                            if r.sub[1] != 0 || r.sub[0] != ALL_SUBRESOURCES {
                                read.ranged_named.push(r.resource);
                            } else if let Some(t) = read.told.iter_mut().find(|t| t.0 == r.resource) {
                                t.1 = r.layout[1];
                            } else {
                                read.told.push((r.resource, r.layout[1]));
                            }
                        }
                        read.texture(r, flags, hiz_opt);
                    }
                }
                _ => {
                    #[cfg(feature = "diagnostics")]
                    stats::add(stats::UNKNOWN_GROUPS, 1);
                    read.keep(FULL);
                }
            }
        }
    }
    #[cfg(feature = "diagnostics")]
    {
        stats::add(stats::PASSED, read.kept.len() as u64);
        stats::add(stats::DROPPED_BEFORE, u64::from(read.dropped[0]));
        stats::add(stats::DROPPED_AFTER, u64::from(read.dropped[1]));
        stats::add(stats::CALLS, 1);
        stats::add(stats::TEXTURES_PASSED, read.textures.len() as u64);
        stats::add(stats::TEXTURES_REFUSED, u64::from(read.refused));
        if read.kept.is_empty() && read.textures.is_empty() {
            stats::add(stats::EMPTY_CALLS, 1);
        }
        if read.orders_indirect {
            stats::add(stats::CALLS_ORDERING_INDIRECT, 1);
        }
    }
}

/// Entry-count threshold above which per-batch dedup promotes from linear scan
/// to capacity-retained hash indexing (`LARP_BARRIER_LOW01_OPT`).
const LINEAR_SCAN_THRESHOLD: usize = 8;



impl Read {
    /// The kept entries that order execute-indirect after them also order
    /// the clamp's read of the record, a compute shader's (`crate::indirect`)
    /// that stands between them and the fetch: SyncAfter EXECUTE_INDIRECT gets
    /// COMPUTE_SHADING, AccessAfter INDIRECT_ARGUMENT gets SHADER_RESOURCE.
    /// (vkd3d-proton's mapping of the two has both already; D3D12 does not
    /// promise it.)
    fn widen(&mut self) {
        for g in &mut self.kept {
            let before = *g;
            if g.sync[1] & SYNC_EXECUTE_INDIRECT != 0 {
                g.sync[1] |= SYNC_COMPUTE_SHADING;
            }
            if g.access[1] & ACCESS_INDIRECT_ARGUMENT != 0 {
                g.access[1] |= ACCESS_SHADER_RESOURCE;
            }
            self.widened += u32::from(*g != before);
        }
    }

    /// The kept entries whose access pair D3D12 refuses in a global barrier
    /// ([`Global::global_takes`]: the title states them of one buffer)
    /// keep their syncs and narrow incompatible access bits instead of
    /// widening both sides to `ACCESS_COMMON` whenever possible.
    fn host_access(&mut self) {
        for g in &mut self.kept {
            if !g.global_takes() {
                g.access = [ACCESS_COMMON, ACCESS_COMMON];
                self.any_access += 1;
            }
        }
        #[cfg(feature = "diagnostics")]
        stats::add(stats::ANY_ACCESS, u64::from(self.any_access));
    }

    /// Deduplicates `self.kept`, subsumes narrow globals under [`FULL`] or
    /// wider globals, and merges compatible globals when `LARP_BARRIER_NARROW`
    /// or `LARP_BARRIER_COALESCE` is enabled.
    fn compact_globals(&mut self) {
        self.compact_globals_with(narrow_enabled(), coalesce_enabled(), low01_opt_enabled());
    }

    fn compact_globals_with(&mut self, narrow: bool, coalesce: bool, low01_opt: bool) {
        if (!narrow && !coalesce) || self.kept.len() <= 1 {
            return;
        }
        if low01_opt {
            compact_globals_in_place(&mut self.kept, narrow, coalesce, true);
        } else {
            let mut compacted = Vec::with_capacity(self.kept.len());
            let src = std::mem::take(&mut self.kept);
            merge_globals_opts(&mut compacted, &src, narrow, coalesce, true, false);
            self.kept = compacted;
        }
    }

    /// One texture entry of a group, as a barrier on the texture's host
    /// texture (made now if it is not: the module's notes), with what it
    /// says to the list and to the texture's twin.
    fn texture(&mut self, r: &TextureRecord, flags: BarrierFlags, hiz_opt: bool) {
        use windows::core::Interface;
        let resource = r.resource as crate::object::This;
        let Some((copy, twin)) = (!resource.is_null())
            .then(|| crate::resource::host_side(resource))
            .flatten()
        else {
            self.refused += 1;
            return;
        };
        // A texture of the layer's own (an object at a loaded handle,
        // `crate::resource::HostTexture::rest`): its uses move it.
        if copy.rest().is_some() {
            return;
        }
        let depth_unordered = crate::resource::depth_and_unordered(resource);
        let [before, after] = [0, 1].map(|i| side(r.layout[i], r.access[i], r.sync[i], depth_unordered));
        let copy_raw = copy.texture.as_raw();
        let copy_ptr = std::sync::Arc::as_ptr(&copy) as usize;
        let at = if flags.low01_opt() && (self.copies.len() >= LINEAR_SCAN_THRESHOLD || !self.copy_index.is_empty()) {
            if self.copy_index.is_empty() {
                for (i, c) in self.copies.iter().enumerate() {
                    self.copy_index.insert(std::sync::Arc::as_ptr(c) as usize, i);
                }
            }
            match self.copy_index.get(&copy_ptr) {
                Some(&at) => at,
                None => {
                    let at = self.copies.len();
                    self.copies.push(copy);
                    self.copy_index.insert(copy_ptr, at);
                    at
                }
            }
        } else {
            match self.copies.iter().position(|c| std::sync::Arc::as_ptr(c) as usize == copy_ptr) {
                Some(at) => at,
                None => {
                    let at = self.copies.len();
                    self.copies.push(copy);
                    at
                }
            }
        };
        if let Some(twin) = twin {
            // The shaders' unordered access is the twin's, a texture the
            // entry does not name: its sync and access also as a global
            // barrier, which orders the twin's writes and reads as the
            // entry orders the depth texture's.
            if twin_needs_global(r) {
                self.take(Global { sync: r.sync, access: r.access });
            }
            if let Some(to_twin) = twin_copy_direction(r.layout, r.flags, hiz_opt) {
                let tex_idx = self.textures.len();
                self.twins.push((to_twin, at, twin, r.sub, tex_idx));
            }
        }
        let tex = Texture {
            sync: [before.2, after.2],
            access: [before.1, after.1],
            layout: [before.0, after.0],
            resource: copy_raw,
            sub: r.sub,
            flags: r.flags,
        };
        self.textures.push(tex);
        self.says.push((at, written_layout(r.layout[1])));
    }

    /// R-253: elides provably dead depth-twin copies inside the current
    /// `Barrier()` batch (superseded by a later `DISCARD`/`LAYOUT_UNDEFINED`
    /// barrier, duplicated same-direction copy, or same-batch `UAV -> X -> UAV`
    /// round-trip with no intervening GPU commands).
    fn elide_dead_twins(&mut self) {
        if self.twins.is_empty() {
            return;
        }
        self.twin_meta.clear();
        self.twin_meta.extend(
            self.twins
                .iter()
                .map(|(to_twin, at, _, sub, tex_idx)| (*to_twin, *at, *sub, *tex_idx)),
        );
        self.twin_barriers.clear();
        self.twin_barriers.extend(
            self.textures
                .iter()
                .zip(&self.says)
                .map(|(t, &(at, _))| (at, t.layout, t.sub, t.flags)),
        );
        compute_twin_keep_mask_into(
            &self.twin_meta,
            &self.twin_barriers,
            false,
            &mut self.twin_keep,
        );
        let mut idx = 0;
        self.twins.retain(|_| {
            let k = self.twin_keep[idx];
            idx += 1;
            k
        });
    }

    fn keep(&mut self, g: Global) {
        self.orders_indirect |= g.orders_indirect();
        self.kept.push(g);
    }

    /// One entry of a group: kept, dropped, or made [`FULL`].
    fn take(&mut self, g: Global) {
        if !g.known() {
            #[cfg(feature = "diagnostics")]
            stats::add(stats::UNKNOWN_VALUES, 1);
            self.keep(FULL);
        } else if g.sync[0] == SYNC_NONE {
            self.dropped[0] += 1;
        } else if g.sync[1] == SYNC_NONE {
            self.dropped[1] += 1;
        } else {
            self.keep(g);
        }
    }

    /// One buffer entry of a title group with R-211 per-resource coalescing
    /// and pure read-after-read / duplicate UAV barrier elision inside a batch.
    #[cfg(test)]
    fn take_buffer(&mut self, resource: usize, offset: u64, size: u64, g: Global) {
        self.take_buffer_with(resource, offset, size, g, low01_opt_enabled());
    }

    fn take_buffer_with(&mut self, resource: usize, offset: u64, size: u64, g: Global, low01_opt: bool) {
        if !g.known() {
            #[cfg(feature = "diagnostics")]
            stats::add(stats::UNKNOWN_VALUES, 1);
            self.keep(FULL);
            return;
        }
        if g.sync[0] == SYNC_NONE {
            self.dropped[0] += 1;
            return;
        }
        if g.sync[1] == SYNC_NONE {
            self.dropped[1] += 1;
            return;
        }
        // Elide pure read-after-read buffer barriers (no layout change, no
        // write on either side, and does not order execute-indirect).
        if is_read_only_access(g.access[0])
            && is_read_only_access(g.access[1])
            && !g.orders_indirect()
            && ((g.sync[0] | g.sync[1]) & SYNC_SPLIT) == 0
        {
            return;
        }
        // Coalesce duplicate / back-to-back barriers on the same buffer+range
        // within the same batch (zero GPU work between them).
        if low01_opt && (self.seen_buffers.len() >= LINEAR_SCAN_THRESHOLD || !self.seen_buffers_map.is_empty()) {
            if self.seen_buffers_map.is_empty() {
                for &(res, off, sz, prev_g, idx) in &self.seen_buffers {
                    self.seen_buffers_map.insert((res, off, sz), (prev_g, idx));
                }
            }
            let key = (resource, offset, size);
            if let Some((prev, kept_idx)) = self.seen_buffers_map.get_mut(&key) {
                if *prev == g {
                    return;
                }
                if prev.access == [ACCESS_UNORDERED_ACCESS, ACCESS_UNORDERED_ACCESS]
                    && g.access == [ACCESS_UNORDERED_ACCESS, ACCESS_UNORDERED_ACCESS]
                    && ((prev.sync[0] | prev.sync[1] | g.sync[0] | g.sync[1]) & SYNC_SPLIT) == 0
                {
                    let merged = Global {
                        sync: [union_sync(prev.sync[0], g.sync[0]), union_sync(prev.sync[1], g.sync[1])],
                        access: prev.access,
                    };
                    if merged == *prev {
                        return;
                    }
                    if let Some(slot) = self.kept.get_mut(*kept_idx) {
                        *slot = merged;
                        *prev = merged;
                        self.orders_indirect |= merged.orders_indirect();
                        return;
                    }
                }
            }
            let kept_idx = self.kept.len();
            self.seen_buffers_map.insert(key, (g, kept_idx));
            self.keep(g);
            return;
        }
        if let Some((_, _, _, prev, kept_idx)) = self
            .seen_buffers
            .iter_mut()
            .rev()
            .find(|(res, off, sz, _, _)| *res == resource && *off == offset && *sz == size)
        {
            if *prev == g {
                return;
            }
            // Back-to-back pure UAV barriers on the same resource+range with no
            // intervening GPU write: widen syncs in place if needed.
            if prev.access == [ACCESS_UNORDERED_ACCESS, ACCESS_UNORDERED_ACCESS]
                && g.access == [ACCESS_UNORDERED_ACCESS, ACCESS_UNORDERED_ACCESS]
                && ((prev.sync[0] | prev.sync[1] | g.sync[0] | g.sync[1]) & SYNC_SPLIT) == 0
            {
                let merged = Global {
                    sync: [union_sync(prev.sync[0], g.sync[0]), union_sync(prev.sync[1], g.sync[1])],
                    access: prev.access,
                };
                if merged == *prev {
                    return;
                }
                if low01_opt {
                    if let Some(slot) = self.kept.get_mut(*kept_idx) {
                        *slot = merged;
                        *prev = merged;
                        self.orders_indirect |= merged.orders_indirect();
                        return;
                    }
                } else if let Some(slot) = self.kept.iter_mut().rev().find(|k| **k == *prev) {
                    *slot = merged;
                    *prev = merged;
                    self.orders_indirect |= merged.orders_indirect();
                    return;
                }
            }
        }
        let kept_idx = self.kept.len();
        self.seen_buffers.push((resource, offset, size, g, kept_idx));
        self.keep(g);
    }
}

fn twin_needs_global(record: &TextureRecord) -> bool {
    static TRIM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let trim = *TRIM.get_or_init(|| {
        let on = std::env::var_os("LARP_TWIN_SKIP_UNUSED_GLOBAL").is_some_and(|v| v == "1");
        tracing::info!(on, "barriers: omit unused global depth-twin waits");
        on
    });
    const DEPTH_ACCESS: u32 = ACCESS_DEPTH_STENCIL_READ | ACCESS_DEPTH_STENCIL_WRITE;
    // Both sides name depth access exclusively. Any shader, copy, split or
    // unknown access keeps the original global ordering.
    let depth_only = record.access.iter().all(|&access| access != 0 && access & !DEPTH_ACCESS == 0)
        && record.layout.iter().all(|layout| matches!(*layout, LAYOUT_DEPTH_STENCIL_READ | LAYOUT_DEPTH_STENCIL_WRITE));
    !trim || !depth_only || !(Global { sync: record.sync, access: record.access }).known()
        || (record.sync[0] | record.sync[1]) & SYNC_SPLIT != 0
}

/// The ops line of a title call `(count, groups)` that [`read`] read into
/// `read`: each entry in the title's order, then what was kept, and what the
/// host was given (`recorded`).
#[cfg(feature = "diagnostics")]
pub(crate) fn describe(count: u32, groups: *const u8, read: &Read, recorded: &str) -> String {
    let mut text = String::from("title barriers:");
    if groups.is_null() || count > MOST_GROUPS {
        text.push_str(&format!(" {count} groups at {groups:?}: not read"));
    } else {
        // SAFETY: as in `read`.
        let groups = unsafe { std::slice::from_raw_parts(groups.cast::<Group>(), count as usize) };
        let mut first = true;
        for group in groups {
            let mut entry = |s: String| {
                text.push_str(if first { " " } else { "; " });
                text.push_str(&s);
                first = false;
            };
            match group.kind {
                _ if group.records.is_null() || group.count == 0 || group.count > MOST_RECORDS => {
                    entry(format!("group of type {} with {} records: not read", group.kind, group.count))
                }
                GROUP_BUFFER => {
                    // SAFETY: as in `read`.
                    let records = unsafe {
                        std::slice::from_raw_parts(group.records.cast::<BufferRecord>(), group.count as usize)
                    };
                    for r in records {
                        let range = if (r.offset, r.size) == (0, u64::MAX) {
                            String::new()
                        } else {
                            format!(" range {:#x}+{:#x}", r.offset, r.size)
                        };
                        entry(format!(
                            "buffer {:#x}{range} {}",
                            r.resource,
                            Global { sync: r.sync, access: r.access }.text()
                        ));
                    }
                }
                GROUP_TEXTURE => {
                    // SAFETY: as in `read`.
                    let records = unsafe {
                        std::slice::from_raw_parts(group.records.cast::<TextureRecord>(), group.count as usize)
                    };
                    for r in records {
                        let s = r.sub;
                        entry(format!(
                            "texture {:#x} sub {}+{} {}+{} plane {}+{} {} layout {}>{} flags {:#x}",
                            r.resource,
                            s[0],
                            s[1],
                            s[2],
                            s[3],
                            s[4],
                            s[5],
                            Global { sync: r.sync, access: r.access }.text(),
                            layout_name(r.layout[0]),
                            layout_name(r.layout[1]),
                            r.flags
                        ));
                    }
                }
                kind => entry(format!("group of unknown type {kind} with {} records", group.count)),
            }
        }
    }
    let widened = if read.widened > 0 {
        format!(" ({} given COMPUTE_SHADING / SHADER_RESOURCE for the clamp's read)", read.widened)
    } else {
        String::new()
    };
    let widened = if read.any_access > 0 {
        format!("{widened} ({} given any access: pairs no global barrier takes)", read.any_access)
    } else {
        widened
    };
    text.push_str(&format!(
        " -> {} global{widened}, {} dropped (SyncBefore NONE {}, SyncAfter NONE {}){}; {recorded}",
        read.kept.len(),
        read.dropped[0] + read.dropped[1],
        read.dropped[0],
        read.dropped[1],
        if read.orders_indirect { ", orders execute-indirect" } else { "" },
    ));
    text
}

/// A wait of the layer's own: what follows it, and why.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    /// After the clamp's dispatch, before the executions read its scratch
    /// (`crate::indirect`).
    ClampAfter,
    /// Before a copy on the card (`crate::list` `copy_owned`, the texture
    /// and buffer copies of memory the GPU owns).
    CopyBefore,
    BufferCopyBefore,
    /// Between the two copies through a list buffer of `copy_owned`.
    CopyBetween,
    /// After a copy on the card.
    CopyAfter,
    BufferCopyAfter,
    /// Before the byte dump's copies (`LARP_DUMP_DRAW_BYTES`).
    #[cfg(feature = "diagnostics")]
    Dump,
}

impl Wait {
    /// The global barrier it is: from the accesses that may have written
    /// what follows reads, to the access that follows.
    /// - After the clamp: its compute writes before; the fetch after.
    /// - Before a copy: earlier accesses, including copies and uploads
    ///   recorded outside this helper; the copy after, named by its sync.
    /// - Between the two copies through a list buffer: the first copy's
    ///   read of a range the second writes.
    /// - After a copy: its reads and writes before; anything after.
    /// - Before the dump's copies: anything before; the copies after.
    ///
    /// A global barrier whose access before is any (COMMON) has any after:
    /// D3D12 refuses another (the list does not close; vkd3d-proton takes
    /// it), so such a wait names what follows by its sync.
    fn global_with(self, narrow: bool) -> Global {
        match self {
            Wait::ClampAfter => Global {
                sync: [SYNC_COMPUTE_SHADING, SYNC_EXECUTE_INDIRECT],
                access: [ACCESS_UNORDERED_ACCESS, ACCESS_INDIRECT_ARGUMENT],
            },
            Wait::CopyBefore | Wait::BufferCopyBefore if narrow => Global {
                sync: [SYNC_ALL_SHADING | SYNC_COPY, SYNC_COPY],
                access: [
                    ACCESS_UNORDERED_ACCESS
                        | ACCESS_SHADER_RESOURCE
                        | ACCESS_CONSTANT_BUFFER
                        | ACCESS_VERTEX_BUFFER
                        | ACCESS_COPY_DEST
                        | ACCESS_COPY_SOURCE,
                    ACCESS_COPY_SOURCE | ACCESS_COPY_DEST,
                ],
            },
            Wait::CopyBefore | Wait::BufferCopyBefore => Global { sync: [SYNC_ALL, SYNC_COPY], access: [ACCESS_COMMON, ACCESS_COMMON] },
            Wait::CopyBetween => Global { sync: [SYNC_COPY, SYNC_COPY], access: [ACCESS_COPY_SOURCE, ACCESS_COPY_DEST] },
            Wait::CopyAfter | Wait::BufferCopyAfter if narrow => Global {
                sync: [
                    SYNC_COPY,
                    SYNC_ALL_SHADING | SYNC_INDEX_INPUT | SYNC_EXECUTE_INDIRECT | SYNC_COPY | SYNC_BUILD_RTAS,
                ],
                access: [ACCESS_COPY_DEST | ACCESS_COPY_SOURCE, BUFFER_COMMON_ACCESS],
            },
            Wait::CopyAfter | Wait::BufferCopyAfter => Global { sync: [SYNC_COPY, SYNC_ALL], access: [ACCESS_COPY_SOURCE | ACCESS_COPY_DEST, ACCESS_COMMON] },
            #[cfg(feature = "diagnostics")]
            Wait::Dump => Global { sync: [SYNC_ALL, SYNC_COPY], access: [ACCESS_COMMON, ACCESS_COMMON] },
        }
    }

    fn global(self, list: &HostList) -> Global {
        if matches!(self, Wait::BufferCopyBefore | Wait::BufferCopyAfter) {
            static SCOPED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let enabled = *SCOPED.get_or_init(|| {
                let on = std::env::var_os("LARP_SCOPED_COPY_BARRIER").is_some_and(|v| v == "1");
                tracing::info!(on, "barriers: scope buffer-only copy waits on direct lists");
                on
            });
            // The narrowed mask includes stages specific to direct lists.
            if enabled && unsafe { list.list.GetType() } == windows::Win32::Graphics::Direct3D12::D3D12_COMMAND_LIST_TYPE_DIRECT {
                let (sync, access) = if crate::rt::active() {
                    (BUFFER_COPY_SYNC | BUFFER_COPY_RT_SYNC, BUFFER_COPY_ACCESS | ACCESS_RTAS_READ | ACCESS_RTAS_WRITE)
                } else {
                    (BUFFER_COPY_SYNC, BUFFER_COPY_ACCESS)
                };
                let copy = ACCESS_COPY_SOURCE | ACCESS_COPY_DEST;
                return if self == Wait::BufferCopyBefore {
                    Global { sync: [sync, SYNC_COPY], access: [access, copy] }
                } else {
                    Global { sync: [SYNC_COPY, sync], access: [copy, access] }
                };
            }
        }
        self.global_with(narrow_enabled())
    }

    #[cfg(feature = "diagnostics")]
    fn name(self) -> &'static str {
        match self {
            Wait::ClampAfter => "after a clamp",
            Wait::CopyBefore => "before a copy on the card",
            Wait::BufferCopyBefore => "before a buffer copy on the card",
            Wait::CopyBetween => "between the copies through a list buffer",
            Wait::CopyAfter => "after a copy on the card",
            Wait::BufferCopyAfter => "after a buffer copy on the card",
            Wait::Dump => "before the dump's copies of the draw above",
        }
    }

    #[cfg(feature = "diagnostics")]
    fn site(self) -> usize {
        match self {
            Wait::ClampAfter => stats::SITE_CLAMP_AFTER,
            Wait::CopyBefore | Wait::BufferCopyBefore => stats::SITE_COPY_BEFORE,
            Wait::CopyBetween => stats::SITE_COPY_BETWEEN,
            Wait::CopyAfter | Wait::BufferCopyAfter => stats::SITE_COPY_AFTER,
            Wait::Dump => stats::SITE_DUMP,
        }
    }
}

/// One deferred enhanced `Barrier` call buffered on a barrier-only list
/// until either a non-barrier GPU command arrives on that list or
/// submission merges consecutive barrier-only lists into one list.
#[derive(Clone, Default)]
#[allow(dead_code)]
pub(crate) struct BarrierBatch {
    pub(crate) globals: Vec<Global>,
    pub(crate) textures: Vec<Texture>,
}

// SAFETY: `Texture::resource` is a borrowed raw pointer to a host texture
// kept alive by the owning `HostList::named` / flight until the GPU finishes.
unsafe impl Send for BarrierBatch {}

impl BarrierBatch {
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn test_texture(sub: [u32; 6], layout_after: u32) -> Texture {
    Texture {
        sync: [0, 0],
        access: [0, 0],
        layout: [0, layout_after],
        resource: std::ptr::null_mut(),
        sub,
        flags: 0,
    }
}

/// Whether `g` is a valid non-split global barrier subsumed by [`FULL`].
/// Valid D3D12 sync masks never combine `SYNC_ALL` with other bits.
fn is_subsumed_by_full(g: Global) -> bool {
    let valid = |s: u32| s != SYNC_NONE && (s & SYNC_SPLIT == 0) && (s == SYNC_ALL || s & SYNC_ALL == 0);
    valid(g.sync[0]) && valid(g.sync[1])
}


/// Whether valid non-split global barrier `sup` completely subsumes `sub`.
#[inline]
fn global_subsumes(sup: Global, sub: Global) -> bool {
    if !access_covers(sup.access[0], sub.access[0]) || !access_covers(sup.access[1], sub.access[1]) {
        return false;
    }
    let expand = barrier_narrow_opt_enabled();
    sync_covers_opts(sup.sync[0], sub.sync[0], expand) && sync_covers_opts(sup.sync[1], sub.sync[1], expand)
}

/// Attempts to coalesce two non-split global barriers into one without adding
/// false pipeline dependencies.
/// - Same `sync` (`a.sync == b.sync`): unions accesses if `global_takes()`.
/// - When `merge_axes` is true and `a.access == b.access`:
///   - Same `sync[0]`: unions `sync[1]`.
///   - Same `sync[1]`: unions `sync[0]`.
fn try_coalesce_globals(a: Global, b: Global, merge_axes: bool) -> Option<Global> {
    if ((a.sync[0] | a.sync[1] | b.sync[0] | b.sync[1]) & SYNC_SPLIT) != 0 {
        return None;
    }
    if a.sync == b.sync {
        let candidate = Global {
            sync: a.sync,
            access: [union_access(a.access[0], b.access[0]), union_access(a.access[1], b.access[1])],
        };
        if candidate.global_takes() {
            return Some(candidate);
        }
    }
    if merge_axes && a.access == b.access {
        if a.sync[0] == b.sync[0] {
            return Some(Global {
                sync: [a.sync[0], union_sync(a.sync[1], b.sync[1])],
                access: a.access,
            });
        }
        if a.sync[1] == b.sync[1] {
            return Some(Global {
                sync: [union_sync(a.sync[0], b.sync[0]), a.sync[1]],
                access: a.access,
            });
        }
    }
    None
}

/// Prune entries covered by a widened barrier. On the last input, a merge
/// may have made another entry compatible. Fold it during the same scan,
/// once no later input can benefit from the original separate scopes.
fn prune_merged_globals(globals: &mut [Global], idx: usize, last: bool, merge_axes: bool) -> usize {
    let mut widened = globals[idx];
    let mut slot = idx;
    let mut kept = 0;
    for i in 0..globals.len() {
        let g = globals[i];
        if i == idx {
            slot = kept;
        } else if global_subsumes(widened, g) {
            continue;
        } else if last && let Some(c) = try_coalesce_globals(widened, g, merge_axes) {
            widened = c;
            continue;
        } else {
            globals[kept] = g;
        }
        kept += 1;
    }
    globals[slot] = widened;
    kept
}

/// Compacts `globals` strictly in place (zero heap allocations, retaining
/// capacity), deduplicating entries, subsuming narrow globals under [`FULL`],
/// and coalescing compatible globals when `coalesce` is true.
fn compact_globals_in_place(globals: &mut Vec<Global>, narrow: bool, coalesce: bool, merge_axes: bool) {
    compact_globals_in_place_p3(globals, narrow, coalesce, merge_axes, barriers_watch_p3_opt_enabled());
}

fn compact_globals_in_place_p3(
    globals: &mut Vec<Global>,
    narrow: bool,
    coalesce: bool,
    merge_axes: bool,
    p3_opt: bool,
) {
    if (!narrow && !coalesce) || globals.len() <= 1 {
        return;
    }
    if globals.contains(&FULL) {
        let mut write = 0usize;
        for read in 0..globals.len() {
            let g = globals[read];
            if g != FULL && !is_subsumed_by_full(g) && !globals[..write].contains(&g) {
                globals[write] = g;
                write += 1;
            }
        }
        globals.truncate(write);
        if write == 0 {
            globals.push(FULL);
        } else {
            globals.insert(0, FULL);
        }
        return;
    }
    if !coalesce {
        let mut write = 0usize;
        for read in 0..globals.len() {
            let g = globals[read];
            if !globals[..write].contains(&g) {
                globals[write] = g;
                write += 1;
            }
        }
        globals.truncate(write);
        return;
    }
    let mut write = 0usize;
    for read in 0..globals.len() {
        let g = globals[read];
        if globals[..write].iter().any(|&e| e == g || global_subsumes(e, g)) {
            continue;
        }
        let mut kept = 0usize;
        for i in 0..write {
            if !global_subsumes(g, globals[i]) {
                globals[kept] = globals[i];
                kept += 1;
            }
        }
        write = kept;
        let mut merged_at = None;
        for (idx, existing) in globals[..write].iter_mut().enumerate() {
            if let Some(c) = try_coalesce_globals(*existing, g, merge_axes) {
                *existing = c;
                merged_at = Some(idx);
                break;
            }
        }
        if let Some(idx) = merged_at {
            if p3_opt {
                let last = read + 1 == globals.len();
                write = prune_merged_globals(&mut globals[..write], idx, last, merge_axes);
            }
        } else {
            globals[write] = g;
            write += 1;
        }
    }
    globals.truncate(write);
}

/// Merges `src` into `dst`, deduplicating entries, subsuming narrow globals
/// under [`FULL`] when `narrow` is true, and (when `coalesce` is true)
/// eliminating strictly-subsumed globals and coalescing compatible globals.
fn merge_globals_opts(
    dst: &mut Vec<Global>,
    src: &[Global],
    narrow: bool,
    coalesce: bool,
    merge_axes: bool,
    low01_opt: bool,
) {
    merge_globals_opts_p3(dst, src, narrow, coalesce, merge_axes, low01_opt, barriers_watch_p3_opt_enabled());
}

fn merge_globals_opts_p3(
    dst: &mut Vec<Global>,
    src: &[Global],
    narrow: bool,
    coalesce: bool,
    merge_axes: bool,
    low01_opt: bool,
    p3_opt: bool,
) {
    if !narrow && !coalesce {
        for &g in src {
            if !dst.contains(&g) {
                dst.push(g);
            }
        }
        return;
    }
    if (narrow || coalesce) && (dst.contains(&FULL) || src.contains(&FULL)) {
        if low01_opt {
            let mut write = 0usize;
            for read in 0..dst.len() {
                let g = dst[read];
                if g != FULL && !is_subsumed_by_full(g) && !dst[..write].contains(&g) {
                    dst[write] = g;
                    write += 1;
                }
            }
            dst.truncate(write);
            for &g in src {
                if g != FULL && !is_subsumed_by_full(g) && !dst.contains(&g) {
                    dst.push(g);
                }
            }
            if dst.is_empty() {
                dst.push(FULL);
            } else {
                dst.insert(0, FULL);
            }
            return;
        }
        let mut kept = Vec::with_capacity(1);
        kept.push(FULL);
        for g in dst.drain(..).chain(src.iter().copied()) {
            if g != FULL && !is_subsumed_by_full(g) && !kept.contains(&g) {
                kept.push(g);
            }
        }
        *dst = kept;
        return;
    }
    if !coalesce {
        for &g in src {
            if !dst.contains(&g) {
                dst.push(g);
            }
        }
        return;
    }
    for (read, &g) in src.iter().enumerate() {
        if dst.iter().any(|&e| e == g || global_subsumes(e, g)) {
            continue;
        }
        // Drop any existing entries strictly subsumed by `g`.
        dst.retain(|&e| !global_subsumes(g, e));
        // Try coalescing with an existing entry in `dst`.
        let mut merged_at = None;
        for (idx, existing) in dst.iter_mut().enumerate() {
            if let Some(c) = try_coalesce_globals(*existing, g, merge_axes) {
                *existing = c;
                merged_at = Some(idx);
                break;
            }
        }
        if let Some(idx) = merged_at {
            if p3_opt {
                let write = prune_merged_globals(dst, idx, read + 1 == src.len(), merge_axes);
                dst.truncate(write);
            }
        } else {
            dst.push(g);
        }
    }
}

#[cfg(test)]
mod global_merge_tests {
    use super::*;

    #[test]
    fn shading_scope_excludes_ray_tracing() {
        for shading in [SYNC_ALL_SHADING, SYNC_NON_PIXEL_SHADING] {
            assert!(sync_covers_opts(shading, SYNC_COMPUTE_SHADING, true));
            assert!(!sync_covers_opts(shading, SYNC_RAYTRACING, true));
            assert!(!sync_covers_opts(shading, SYNC_SPLIT, true));
        }
        assert!(!sync_covers_opts(SYNC_NON_PIXEL_SHADING, SYNC_PIXEL_SHADING, true));
        assert!(!access_covers(ACCESS_UNORDERED_ACCESS, ACCESS_COMMON));
    }

    #[test]
    fn same_sync_merge_unlocks_another_stage() {
        let uav = ACCESS_UNORDERED_ACCESS;
        let srv = ACCESS_SHADER_RESOURCE;
        let first = Global { sync: [SYNC_COMPUTE_SHADING, SYNC_VERTEX_SHADING], access: [uav, srv] };
        let second = Global { sync: [SYNC_COMPUTE_SHADING, SYNC_PIXEL_SHADING], access: [uav, uav | srv] };
        let last = Global { access: [uav, uav], ..first };
        let mut globals = vec![first, second, last];
        compact_globals_in_place_p3(&mut globals, false, true, true, true);
        let expected = Global { sync: [first.sync[0], first.sync[1] | second.sync[1]], ..second };
        assert_eq!(globals, [expected]);
    }
}

#[inline]
fn is_split_texture(t: &Texture) -> bool {
    ((t.sync[0] | t.sync[1]) & SYNC_SPLIT) != 0
}

#[inline]
fn is_split_buffer(b: &Buffer) -> bool {
    ((b.sync[0] | b.sync[1]) & SYNC_SPLIT) != 0
}

/// Whether `b1` is a `SYNC_SPLIT` begin and `b2` is its exact matching
/// `SYNC_SPLIT` end for the same texture + subresource range.
fn is_matching_split_texture_pair(b1: &Texture, b2: &Texture) -> bool {
    b1.resource == b2.resource
        && b1.sub == b2.sub
        && b1.sync[1] == SYNC_SPLIT
        && b1.sync[0] != SYNC_SPLIT
        && b2.sync[0] == SYNC_SPLIT
        && b2.sync[1] != SYNC_SPLIT
        && b1.access == b2.access
        && b1.layout == b2.layout
        && b1.flags == b2.flags
}

/// Whether `b1` is a `SYNC_SPLIT` begin and `b2` is its exact matching
/// `SYNC_SPLIT` end for the same buffer + range.
fn is_matching_split_buffer_pair(b1: &Buffer, b2: &Buffer) -> bool {
    b1.resource == b2.resource
        && b1.offset == b2.offset
        && b1.size == b2.size
        && b1.sync[1] == SYNC_SPLIT
        && b1.sync[0] != SYNC_SPLIT
        && b2.sync[0] == SYNC_SPLIT
        && b2.sync[1] != SYNC_SPLIT
        && b1.access == b2.access
}

/// Whether a texture barrier is a pure no-op that can be elided safely:
/// same layout before and after (not `UNDEFINED`), no `DISCARD`, not split,
/// and either both sides are strictly read-only (`!is_write_access`) or either
/// sync is `SYNC_NONE`.
fn is_elidable_texture_noop(t: &Texture) -> bool {
    t.layout[0] == t.layout[1]
        && t.layout[0] != LAYOUT_UNDEFINED
        && t.flags == 0
        && !is_split_texture(t)
        && ((is_read_only_access(t.access[0]) && is_read_only_access(t.access[1]))
            || t.sync[0] == SYNC_NONE
            || t.sync[1] == SYNC_NONE)
}

/// Whether a buffer barrier is a pure read-after-read or `SYNC_NONE` no-op
/// that can be elided safely (buffers have no layout transitions).
fn is_elidable_buffer_noop(b: &Buffer) -> bool {
    !is_split_buffer(b)
        && ((is_read_only_access(b.access[0]) && is_read_only_access(b.access[1]))
            || b.sync[0] == SYNC_NONE
            || b.sync[1] == SYNC_NONE)
}

/// Whether two `D3D12_BARRIER_SUBRESOURCE_RANGE`s are provably disjoint.
fn subresources_disjoint(a: [u32; 6], b: [u32; 6]) -> bool {
    if a[1] == 0 && b[1] == 0 && a[0] != ALL_SUBRESOURCES && b[0] != ALL_SUBRESOURCES {
        return a[0] != b[0];
    }
    if a[1] > 0 && b[1] > 0 {
        let disjoint_1d = |s0: u32, n0: u32, s1: u32, n1: u32| -> bool {
            s0.saturating_add(n0) <= s1 || s1.saturating_add(n1) <= s0
        };
        if disjoint_1d(a[0], a[1], b[0], b[1])
            || (a[3] > 0 && b[3] > 0 && disjoint_1d(a[2], a[3], b[2], b[3]))
            || (a[5] > 0 && b[5] > 0 && disjoint_1d(a[4], a[5], b[4], b[5]))
        {
            return true;
        }
    }
    false
}

/// Whether two consecutive texture barriers on the same resource + subresource
/// range (with no intervening GPU work) can be coalesced into one D3D12-legal
/// texture barrier.
fn can_coalesce_textures(b1: &Texture, b2: &Texture) -> bool {
    if b1.resource != b2.resource || b1.sub != b2.sub {
        return false;
    }
    if is_matching_split_texture_pair(b1, b2) {
        return true;
    }
    b1.layout[1] == b2.layout[0]
        && b1.flags == 0
        && b2.flags == 0
        && !is_split_texture(b1)
        && !is_split_texture(b2)
}

/// Coalesces two consecutive texture barriers `b1` (`A -> B`) and `b2` (`B -> C`)
/// into one D3D12-legal barrier (`A -> C`), preserving layout/access/sync
/// compatibility (`SYNC_NONE`/`ACCESS_NO_ACCESS` legality and write hazards).
fn coalesce_texture_pair(b1: Texture, b2: Texture) -> Texture {
    if is_matching_split_texture_pair(&b1, &b2) {
        return Texture { sync: [b1.sync[0], b2.sync[1]], ..b1 };
    }
    let (sync_before, access_before) = if b1.layout[0] == b2.layout[0] {
        (union_sync(b1.sync[0], b2.sync[0]), union_access(b1.access[0], b2.access[0]))
    } else {
        (b1.sync[0], b1.access[0])
    };
    let (sync_after, access_after) = if b1.layout[1] == b2.layout[1] {
        (union_sync(b1.sync[1], b2.sync[1]), union_access(b1.access[1], b2.access[1]))
    } else {
        (b2.sync[1], b2.access[1])
    };
    Texture {
        sync: [sync_before, sync_after],
        access: [access_before, access_after],
        layout: [b1.layout[0], b2.layout[1]],
        resource: b1.resource,
        sub: b1.sub,
        flags: 0,
    }
}

/// Barrier count above which texture/buffer coalescing and slice merging use
/// thread-local capacity-retained hash indexing (`BARRIER_SCRATCH`) instead of
/// O(N^2) linear scans.
const BARRIER_INDEX_THRESHOLD: usize = 12;


/// Runtime toggle for `LARP_GPU_TAIL_OPT` (default ON, `0` for A/B).
///
/// Controls tail-latency optimizations across unaudited `larp-gpu` hot paths:
/// empty-map clear guards in `barriers`, lock-free `WAITED` address-envelope
/// pre-filtering in `list`, and single-probe `heaps` lookup + empty-set clear
/// guard in `memory` (paired with `FxHashMap`/`FxHashSet` replacements across
/// `barriers`, `list`, `memory`, `poolheap`, `indirect`, and `mips`).
#[inline(always)]
pub(crate) fn gpu_tail_opt_enabled() -> bool {
    BarrierFlags::load().gpu_tail_opt()
}

/// Thread-local capacity-retained scratch buffers for O(N) zero-allocation
/// barrier coalescing and batch merging (`LARP_BARRIER_LOW01_OPT`).
#[derive(Default)]
struct BarrierScratch {
    res_head: FxHashMap<usize, u32>,
    prev_same_res: Vec<u32>,
    alive: Vec<bool>,
}

thread_local! {
    static BARRIER_SCRATCH: std::cell::RefCell<BarrierScratch> = Default::default();
}


#[cold]
#[inline(never)]
fn coalesce_texture_barriers_indexed(textures: &mut Vec<Texture>) {
    BARRIER_SCRATCH.with_borrow_mut(|scratch| {
        if !gpu_tail_opt_enabled() || !scratch.res_head.is_empty() {
            scratch.res_head.clear();
        }
        scratch.prev_same_res.clear();
        scratch.alive.clear();
        let mut write = 0usize;
        let mut any_elided = false;
        let len = textures.len();
        for read in 0..len {
            let t = textures[read];
            if is_elidable_texture_noop(&t) {
                continue;
            }
            let res_key = t.resource as usize;
            let mut coalesced = false;
            let mut cur = scratch.res_head.get(&res_key).copied().unwrap_or(u32::MAX);
            while cur != u32::MAX {
                let idx = cur as usize;
                if scratch.alive[idx] && !subresources_disjoint(textures[idx].sub, t.sub) {
                    if can_coalesce_textures(&textures[idx], &t) {
                        let merged = coalesce_texture_pair(textures[idx], t);
                        if is_elidable_texture_noop(&merged) {
                            scratch.alive[idx] = false;
                            any_elided = true;
                        } else {
                            textures[idx] = merged;
                        }
                        coalesced = true;
                    }
                    break;
                }
                cur = scratch.prev_same_res[idx];
            }
            if !coalesced {
                let prev_head = scratch.res_head.insert(res_key, write as u32).unwrap_or(u32::MAX);
                textures[write] = t;
                scratch.prev_same_res.push(prev_head);
                scratch.alive.push(true);
                write += 1;
            }
        }
        if any_elided {
            let mut kept = 0usize;
            for i in 0..write {
                if scratch.alive[i] {
                    textures[kept] = textures[i];
                    kept += 1;
                }
            }
            write = kept;
        }
        textures.truncate(write);
    });
}

fn coalesce_texture_barriers_opts(textures: &mut Vec<Texture>, _low01_opt: bool) {
    if textures.is_empty() {
        return;
    }
    if textures.len() > BARRIER_INDEX_THRESHOLD {
        coalesce_texture_barriers_indexed(textures);
        return;
    }
    let mut write = 0usize;
    let len = textures.len();
    for read in 0..len {
        let t = textures[read];
        if is_elidable_texture_noop(&t) {
            continue;
        }
        let mut coalesced = false;
        let mut elide_idx = None;
        for idx in (0..write).rev() {
            let prev = &mut textures[idx];
            if prev.resource != t.resource {
                continue;
            }
            if subresources_disjoint(prev.sub, t.sub) {
                continue;
            }
            if can_coalesce_textures(prev, &t) {
                let merged = coalesce_texture_pair(*prev, t);
                if is_elidable_texture_noop(&merged) {
                    elide_idx = Some(idx);
                } else {
                    *prev = merged;
                }
                coalesced = true;
            }
            break;
        }
        if let Some(idx) = elide_idx {
            textures.copy_within(idx + 1..write, idx);
            write -= 1;
        } else if !coalesced {
            textures[write] = t;
            write += 1;
        }
    }
    textures.truncate(write);
}

fn coalesce_texture_barriers(textures: &mut Vec<Texture>) {
    coalesce_texture_barriers_opts(textures, low01_opt_enabled());
}

#[allow(dead_code)]
fn try_coalesce_buffer_pair(prev: Buffer, b: Buffer) -> Option<Buffer> {
    if is_matching_split_buffer_pair(&prev, &b) {
        return Some(Buffer { sync: [prev.sync[0], b.sync[1]], ..prev });
    }
    if !is_split_buffer(&prev) && !is_split_buffer(&b) {
        return Some(Buffer {
            sync: [union_sync(prev.sync[0], b.sync[0]), union_sync(prev.sync[1], b.sync[1])],
            access: [
                if prev.access[0] == ACCESS_NO_ACCESS {
                    b.access[0]
                } else if b.access[0] == ACCESS_NO_ACCESS {
                    prev.access[0]
                } else if prev.access[1] == b.access[0] && !is_write_access(prev.access[1]) {
                    prev.access[0]
                } else {
                    union_access(prev.access[0], b.access[0])
                },
                if prev.access[1] == ACCESS_NO_ACCESS {
                    b.access[1]
                } else if b.access[1] == ACCESS_NO_ACCESS {
                    prev.access[1]
                } else {
                    union_access(prev.access[1], b.access[1])
                },
            ],
            resource: prev.resource,
            offset: prev.offset,
            size: prev.size,
        });
    }
    None
}


#[cold]
#[inline(never)]
#[allow(dead_code)]
fn coalesce_buffer_barriers_indexed(buffers: &mut Vec<Buffer>) {
    BARRIER_SCRATCH.with_borrow_mut(|scratch| {
        if !gpu_tail_opt_enabled() || !scratch.res_head.is_empty() {
            scratch.res_head.clear();
        }
        scratch.prev_same_res.clear();
        scratch.alive.clear();
        let mut write = 0usize;
        let mut any_elided = false;
        let len = buffers.len();
        for read in 0..len {
            let b = buffers[read];
            if is_elidable_buffer_noop(&b) {
                continue;
            }
            let res_key = b.resource as usize;
            let mut coalesced = false;
            let mut cur = scratch.res_head.get(&res_key).copied().unwrap_or(u32::MAX);
            while cur != u32::MAX {
                let idx = cur as usize;
                if scratch.alive[idx] && buffers[idx].offset == b.offset && buffers[idx].size == b.size {
                    if let Some(merged) = try_coalesce_buffer_pair(buffers[idx], b) {
                        if is_elidable_buffer_noop(&merged) {
                            scratch.alive[idx] = false;
                            any_elided = true;
                        } else {
                            buffers[idx] = merged;
                        }
                        coalesced = true;
                    }
                    break;
                }
                cur = scratch.prev_same_res[idx];
            }
            if !coalesced {
                let prev_head = scratch.res_head.insert(res_key, write as u32).unwrap_or(u32::MAX);
                buffers[write] = b;
                scratch.prev_same_res.push(prev_head);
                scratch.alive.push(true);
                write += 1;
            }
        }
        if any_elided {
            let mut kept = 0usize;
            for i in 0..write {
                if scratch.alive[i] {
                    buffers[kept] = buffers[i];
                    kept += 1;
                }
            }
            write = kept;
        }
        buffers.truncate(write);
    });
}

#[allow(dead_code)]
fn coalesce_buffer_barriers_opts(buffers: &mut Vec<Buffer>, _low01_opt: bool) {
    if buffers.is_empty() {
        return;
    }
    if buffers.len() > BARRIER_INDEX_THRESHOLD {
        coalesce_buffer_barriers_indexed(buffers);
        return;
    }
    let mut write = 0usize;
    let len = buffers.len();
    for read in 0..len {
        let b = buffers[read];
        if is_elidable_buffer_noop(&b) {
            continue;
        }
        let mut coalesced = false;
        let mut elide_idx = None;
        for idx in (0..write).rev() {
            let prev = &mut buffers[idx];
            if prev.resource != b.resource || prev.offset != b.offset || prev.size != b.size {
                continue;
            }
            if let Some(merged) = try_coalesce_buffer_pair(*prev, b) {
                if is_elidable_buffer_noop(&merged) {
                    elide_idx = Some(idx);
                } else {
                    *prev = merged;
                }
                coalesced = true;
            }
            break;
        }
        if let Some(idx) = elide_idx {
            buffers.copy_within(idx + 1..write, idx);
            write -= 1;
        } else if !coalesced {
            buffers[write] = b;
            write += 1;
        }
    }
    buffers.truncate(write);
}

#[allow(dead_code)]
fn coalesce_buffer_barriers(buffers: &mut Vec<Buffer>) {
    coalesce_buffer_barriers_opts(buffers, low01_opt_enabled());
}


/// Records the wait `wait` of the layer's own into `list`: its global
/// barrier ([`Wait::global`]).
pub(crate) fn wait(list: &HostList, wait: Wait) {
    let global = wait.global(list);
    #[cfg(feature = "diagnostics")]
    {
        let line = || format!("wait (ours, {}): global {}", wait.name(), global.text());
        if wait == Wait::Dump {
            // (Not the dump's draw's number for what follows.)
            crate::capture::keep_last_op(|| list.note_op(line));
        } else {
            list.note_op(line);
        }
        recorded(list, wait.site());
    }
    #[cfg(feature = "diagnostics")]
    crate::passes::by(wait.site());
    list.record_barriers(&[global], &[]);
}

/// One `Barrier` call of the global barriers `globals` and the texture
/// barriers `textures` (not both empty), a group of each kind there is.
pub(crate) fn record_raw(list7: &ID3D12GraphicsCommandList7, globals: &[Global], textures: &[Texture]) {
    record(list7, globals, textures);
}

/// Packs non-empty global, buffer, and texture barrier slices into at most 3
/// homogeneous `D3D12_BARRIER_GROUP` entries for a single `Barrier()` call.
fn pack_barrier_groups(
    globals: &[Global],
    buffers: &[Buffer],
    textures: &[Texture],
) -> ([D3D12_BARRIER_GROUP; 3], usize) {
    let mut groups = [
        D3D12_BARRIER_GROUP::default(),
        D3D12_BARRIER_GROUP::default(),
        D3D12_BARRIER_GROUP::default(),
    ];
    let mut count = 0;
    if !globals.is_empty() {
        groups[count] = D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_GLOBAL,
            NumBarriers: globals.len() as u32,
            Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: globals.as_ptr().cast() },
        };
        count += 1;
    }
    if !buffers.is_empty() {
        groups[count] = D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_BUFFER,
            NumBarriers: buffers.len() as u32,
            Anonymous: D3D12_BARRIER_GROUP_0 { pBufferBarriers: buffers.as_ptr().cast() },
        };
        count += 1;
    }
    if !textures.is_empty() {
        groups[count] = D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_TEXTURE,
            NumBarriers: textures.len() as u32,
            Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: textures.as_ptr().cast() },
        };
        count += 1;
    }
    (groups, count)
}

/// Issues at most one `list7.Barrier(&groups[..count])` call packing all
/// non-empty global, buffer, and texture groups together.
fn record_groups(list7: &ID3D12GraphicsCommandList7, globals: &[Global], buffers: &[Buffer], textures: &[Texture]) {
    let globals = if narrow_enabled()
        && globals.len() > 1
        && globals.contains(&FULL)
        && globals.iter().all(|&g| is_subsumed_by_full(g))
    {
        std::slice::from_ref(&FULL)
    } else {
        globals
    };
    let (groups, count) = pack_barrier_groups(globals, buffers, textures);
    if count == 0 {
        return;
    }
    // SAFETY: an open list; `Global` has `D3D12_GLOBAL_BARRIER`'s layout,
    // `Buffer` `D3D12_BUFFER_BARRIER`'s, and `Texture` `D3D12_TEXTURE_BARRIER`'s;
    // the barriers outlive the call, and the resources they borrow are held by
    // the caller.
    unsafe { list7.Barrier(&groups[..count]) };
}

fn record(list7: &ID3D12GraphicsCommandList7, globals: &[Global], textures: &[Texture]) {
    record_groups(list7, globals, &[], textures);
}

/// A title call `(count, groups)` on `list`: read, and recorded as one
/// `Barrier` call of its buffer entries as global barriers (those
/// ordering execute-indirect widened for the clamp's read,
/// [`Read::widen`]) and its texture entries as texture barriers (nothing
/// when no entry is left), with the copies of depth textures' twins ahead
/// of and behind it ([`Read::twins`]). The list is told what the entries
/// say of each texture (`HostList::stated`). Whether an entry orders
/// execute-indirect after it.
pub(crate) fn title_groups(list: &HostList, count: u32, groups: *const u8) -> bool {
    thread_local! {
        static READ: std::cell::RefCell<Read> = Default::default();
    }
    READ.with_borrow_mut(|read| {
        self::read(count, groups, read);
        read.widen();
        read.host_access();
        read.compact_globals();
        if crate::list::hiz_opt_enabled() && !read.twins.is_empty() {
            read.elide_dead_twins();
        }
        #[cfg(feature = "diagnostics")]
        list.note_op(|| {
            let recorded = if read.kept.is_empty() && read.textures.is_empty() {
                "nothing recorded".to_owned()
            } else {
                format!(
                    "one Barrier call of {} global and {} texture barriers ({} twins given their depth textures, {} depth textures their twins)",
                    read.kept.len(),
                    read.textures.len(),
                    read.twins.iter().filter(|t| t.0).count(),
                    read.twins.iter().filter(|t| !t.0).count(),
                )
            };
            describe(count, groups, read, &recorded)
        });
        #[cfg(feature = "diagnostics")]
        stated(list, read);
        if desc_barrier_opt_enabled() {
            list.stated_batch(&read.copies, &read.textures, &read.says);
        } else {
            for (texture, &(at, says)) in read.textures.iter().zip(&read.says) {
                list.stated(&read.copies[at], texture.sub, texture.layout[1], says);
            }
        }
        let flags = BarrierFlags::load();
        if flags.coalesce() {
            coalesce_texture_barriers(&mut read.textures);
        }
        let r367_opt = false;
        let scoped = flags.scoped_barriers();
        if !read.twins.is_empty() {
            if scoped {
                let mut out_items = Vec::new();
                for (_, at, twin, sub, _) in read.twins.iter().filter(|t| !t.0) {
                    let depth = &read.copies[*at];
                    let fuse_idx = if r367_opt && twin.plane.is_some() {
                        use windows::core::Interface;
                        let twin_out_count = read.twins.iter().filter(|t| !t.0 && t.1 == *at).count();
                        find_fusable_twin_out_barrier(&read.textures, depth.texture.as_raw(), *sub, twin_out_count)
                    } else {
                        None
                    };
                    out_items.push((depth, twin, *sub, fuse_idx));
                }
                if !out_items.is_empty() {
                    let fused = list.twins_out(&out_items);
                    for idx in fused {
                        fuse_twin_out_exit_barrier(&mut read.textures[idx]);
                    }
                }
            } else {
                for (_, at, twin, sub, _) in read.twins.iter().filter(|t| !t.0) {
                    let depth = &read.copies[*at];
                    let fuse_idx = if r367_opt && twin.plane.is_some() {
                        use windows::core::Interface;
                        let twin_out_count = read.twins.iter().filter(|t| !t.0 && t.1 == *at).count();
                        find_fusable_twin_out_barrier(&read.textures, depth.texture.as_raw(), *sub, twin_out_count)
                    } else {
                        None
                    };
                    if list.twin_out(depth, twin, *sub, fuse_idx.is_some())
                        && let Some(idx) = fuse_idx
                    {
                        fuse_twin_out_exit_barrier(&mut read.textures[idx]);
                    }
                }
            }
        }
        if !(read.kept.is_empty() && read.textures.is_empty()) {
            #[cfg(feature = "diagnostics")]
            crate::passes::by(stats::SITE_TITLE);
            list.record_barriers(&read.kept, &read.textures);
            #[cfg(feature = "diagnostics")]
            recorded(list, stats::SITE_TITLE);
        }
        if !read.twins.is_empty() {
            if scoped {
                let in_items: Vec<_> = read
                    .twins
                    .iter()
                    .filter(|t| t.0)
                    .map(|(_, at, twin, sub, _)| (&read.copies[*at], twin, *sub))
                    .collect();
                if !in_items.is_empty() {
                    list.twins_in(&in_items);
                }
            } else {
                for (_, at, twin, sub, _) in read.twins.iter().filter(|t| t.0) {
                    list.twin_in(&read.copies[*at], twin, *sub);
                }
            }
        }
        // (The list holds the textures from here: `HostList::stated`.)
        read.textures.clear();
        read.copies.clear();
        let gpu_tail_opt = flags.gpu_tail_opt();
        if !gpu_tail_opt || !read.copy_index.is_empty() {
            read.copy_index.clear();
        }
        if !gpu_tail_opt || !read.seen_buffers_map.is_empty() {
            read.seen_buffers_map.clear();
        }
        read.twins.clear();
        read.orders_indirect
    })
}

/// A legacy transition of the title's (`ResourceBarrier`) of title texture
/// `resource` from state `before` to `after`, of one subresource or all
/// (`u32::MAX`): the texture barrier between the layouts the specification
/// gives the two states, with every access either holds, recorded as a
/// title entry is ([`title_groups`]). A title texture is driven by
/// enhanced barriers alone.
pub(crate) fn title_transition(list: &HostList, resource: usize, subresource: u32, before: u32, after: u32) {
    let layout = [state_layout(before), state_layout(after)];
    let (sync, access) = ([SYNC_ALL, SYNC_ALL], [ACCESS_COMMON, ACCESS_COMMON]);
    let record = TextureRecord {
        sync,
        access,
        layout,
        resource,
        sub: [subresource, 0, 0, 0, 0, 0],
        flags: 0,
        _pad: 0,
    };
    let group = Group { kind: GROUP_TEXTURE, count: 1, records: std::ptr::from_ref(&record).cast() };
    title_groups(list, 1, std::ptr::from_ref(&group).cast());
}

/// Batched version of [`title_transition`]: submits `entries` (`(resource,
/// subresource, before, after)`) as a single [`GROUP_TEXTURE`] group through
/// [`title_groups`], avoiding per-transition `READ` re-entry and lock churn.
#[allow(dead_code)]
pub(crate) fn title_transitions(list: &HostList, entries: &[(usize, u32, u32, u32)]) {
    if entries.is_empty() {
        return;
    }
    if entries.len() == 1 {
        let (resource, subresource, before, after) = entries[0];
        title_transition(list, resource, subresource, before, after);
        return;
    }
    if entries.len() > MOST_RECORDS as usize {
        for chunk in entries.chunks(MOST_RECORDS as usize) {
            title_transitions(list, chunk);
        }
        return;
    }
    let make_record = |(resource, subresource, before, after): (usize, u32, u32, u32)| {
        let layout = [state_layout(before), state_layout(after)];
        let (sync, access) = ([SYNC_ALL, SYNC_ALL], [ACCESS_COMMON, ACCESS_COMMON]);
        TextureRecord {
            sync,
            access,
            layout,
            resource,
            sub: [subresource, 0, 0, 0, 0, 0],
            flags: 0,
            _pad: 0,
        }
    };
    let empty = TextureRecord {
        sync: [0; 2],
        access: [0; 2],
        layout: [0; 2],
        resource: 0,
        sub: [0; 6],
        flags: 0,
        _pad: 0,
    };
    let mut stack = [empty; 16];
    let mut heap: Vec<TextureRecord> = Vec::new();
    let slice: &[TextureRecord] = if entries.len() <= stack.len() {
        for (dst, &entry) in stack.iter_mut().zip(entries) {
            *dst = make_record(entry);
        }
        &stack[..entries.len()]
    } else {
        heap.reserve(entries.len());
        heap.extend(entries.iter().copied().map(make_record));
        &heap
    };
    let group = Group {
        kind: GROUP_TEXTURE,
        count: slice.len() as u32,
        records: slice.as_ptr().cast(),
    };
    title_groups(list, 1, std::ptr::from_ref(&group).cast());
}

/// The title's wait for earlier work (pipeline sync 0x420) on `list`: a
/// global barrier ALL / COMMON to ALL / COMMON.
pub(crate) fn sync_wait(list: &HostList) {
    #[cfg(feature = "diagnostics")]
    crate::passes::by(stats::SITE_SYNC);
    list.record_barriers(&[FULL], &[]);
    #[cfg(feature = "diagnostics")]
    recorded(list, stats::SITE_SYNC);
}

/// The title's wait for earlier work as [`sync_wait`] records it, into
/// `list`, a list of ours.
pub(crate) fn sync_on(list: &ID3D12GraphicsCommandList) -> windows::core::Result<()> {
    record(&list.cast()?, &[FULL], &[]);
    Ok(())
}

/// What `crate::barriers` keeps of a host list's draws and barrier calls
/// (`crate::host::HostList::barrier_marks`), for the list numbered `id`
/// ([`HostList::id`]): taken anew when the number is not the list's now.
#[cfg(feature = "diagnostics")]
#[derive(Default)]
pub(crate) struct Marks {
    id: u64,
    /// A key of the target set of the list's last draw, and the barrier
    /// calls recorded since ([`drawn`]).
    targets: u64,
    since_draw: u32,
    /// Barrier calls of any kind recorded into the list ([`recorded`],
    /// [`other_barrier`]).
    calls: u64,
    /// The title's barrier calls ordering execute-indirect after them, and
    /// its syncs 0x420 ([`title_ordered_indirect`]).
    ordering: u64,
    /// The layout the title's barriers in this list last stated of each
    /// texture they named ([`stated`]): of the whole texture, or none where
    /// its last entry named a range of subresources.
    stated: std::collections::HashMap<usize, Option<u32>>,
    /// The uses in this list of textures no barrier of the list had named,
    /// each its texture, the host state the use needs and the use's place
    /// in the code: counted when the list is submitted ([`submitted`]).
    pending: Vec<(usize, u32, (&'static str, u32))>,
}

#[cfg(feature = "diagnostics")]
fn marks(list: &HostList) -> std::sync::MutexGuard<'_, Marks> {
    let mut marks = list.barrier_marks();
    let id = list.id();
    if marks.id != id {
        *marks = Marks { id, ..Default::default() };
    }
    marks
}

/// Diagnostics: the layouts a title call states of its textures are kept
/// for the list ([`Marks::stated`]), for [`used`] and
/// [`submitted`]. (A texture a call names both whole and by a range counts
/// as named by the range: the call's order between the two is not kept.)
#[cfg(feature = "diagnostics")]
fn stated(list: &HostList, read: &Read) {
    if read.told.is_empty() && read.ranged_named.is_empty() {
        return;
    }
    let mut marks = marks(list);
    for &(resource, after) in &read.told {
        marks.stated.insert(resource, Some(after));
    }
    for &resource in &read.ranged_named {
        marks.stated.insert(resource, None);
    }
}

/// The host states a texture in layout `layout` (a `D3D12_BARRIER_LAYOUT`)
/// may be used in, by the enhanced barriers specification's table of the
/// accesses each layout is compatible with: shader reads 0x40 | 0x80, depth
/// read 0x20 and write 0x10, render target 0x4, unordered access 0x8, copy
/// destination 0x400 and source 0x800, resolve destination 0x1000 and
/// source 0x2000; as the host has the title's layout ([`side`]). A layout
/// not in the table holds none.
#[cfg(feature = "diagnostics")]
fn layout_holds(layout: u32) -> u32 {
    const SHADER: u32 = 0x40 | 0x80;
    match layout {
        // COMMON; GENERIC_READ.
        0 => SHADER | 0x400 | 0x800,
        1 => SHADER | 0x800,
        // RENDER_TARGET, UNORDERED_ACCESS, DEPTH_STENCIL_WRITE and _READ,
        // SHADER_RESOURCE, COPY_SOURCE, COPY_DEST, RESOLVE_SOURCE and _DEST.
        2 => 0x4,
        3 => 0x8,
        4 => 0x10 | 0x20,
        5 => 0x20,
        // (GENERIC_READ on the host, [`side`].)
        6 => SHADER | 0x800,
        7 => 0x800,
        8 => 0x400,
        9 => 0x2000,
        10 => 0x1000,
        // The back buffer handed to the display: the common layout on the
        // host ([`side`]).
        31 => SHADER | 0x400 | 0x800,
        // The direct queue's COMMON, GENERIC_READ, UNORDERED_ACCESS,
        // SHADER_RESOURCE, COPY_SOURCE, COPY_DEST.
        18 => SHADER | 0x400 | 0x800 | 0x8,
        19 => SHADER | 0x800 | 0x20 | 0x2000,
        20 => 0x8,
        21 => SHADER,
        22 => 0x800,
        23 => 0x400,
        _ => 0,
    }
}

/// Diagnostics: a command of the title's in `list` uses title texture
/// `resource` in a way that needs host state `wanted` (the legacy state of
/// the use: a target, a depth target read or written, a shader's read or
/// unordered access, a copy's or resolve's side), at `at` in the code.
/// Counted by what the title's own barriers said of the texture
/// ([`stats::Moved`]): the layer records no layout change for the use, so
/// the layout the title states must hold it. With a barrier of the texture
/// in the list already, by that; else when the list is submitted
/// ([`submitted`]), by the barriers of the lists submitted before it: the
/// title states a list's first use of a texture in a list of its own,
/// recorded when the lists are submitted and submitted ahead of them
/// (`gctx_barrier_record_transition`'s first uses).
#[cfg(feature = "diagnostics")]
pub(crate) fn used(list: &HostList, resource: usize, wanted: u32, at: &'static std::panic::Location<'static>) {
    use stats::Moved;
    let site = (at.file(), at.line());
    let said = {
        let mut marks = marks(list);
        let Some(&said) = marks.stated.get(&resource) else {
            marks.pending.push((resource, wanted, site));
            return;
        };
        said
    };
    count_move(said, wanted, site, [Moved::Stated, Moved::Other, Moved::Ranged]);
}

/// Diagnostics: `list` is submitted, in the title's order. Its uses of
/// textures no barrier of its own had named ([`used`]) are counted
/// by what the lists submitted before it said, and what its own barriers
/// say is kept for the lists after it ([`stats::NAMED`]).
#[cfg(feature = "diagnostics")]
pub(crate) fn submitted(list: &HostList) {
    use stats::Moved;
    let (pending, stated) = {
        let mut marks = marks(list);
        let stated: Vec<(usize, Option<u32>)> = marks.stated.iter().map(|(&r, &s)| (r, s)).collect();
        (std::mem::take(&mut marks.pending), stated)
    };
    if pending.is_empty() && stated.is_empty() {
        return;
    }
    let said: Vec<Option<Option<u32>>> = {
        let mut named = stats::NAMED.lock().unwrap_or_else(|e| e.into_inner());
        let named = named.get_or_insert_with(Default::default);
        let said = pending.iter().map(|p| named.get(&p.0).copied()).collect();
        named.extend(stated);
        said
    };
    for (&(_, wanted, site), said) in pending.iter().zip(said) {
        match said {
            Some(said) => count_move(said, wanted, site, [Moved::EarlierStated, Moved::EarlierOther, Moved::EarlierRanged]),
            None => count_move(None, wanted, site, [Moved::Never; 3]),
        }
    }
}

/// One use counted ([`stats::MOVED`]): `said`, the layout
/// the title's last barrier left the whole texture in (none: it named a
/// range), holds host state `wanted`, does not, or is none, as `classes`.
#[cfg(feature = "diagnostics")]
fn count_move(said: Option<u32>, wanted: u32, site: (&'static str, u32), classes: [stats::Moved; 3]) {
    // (The common state, no bit: held by the common layouts alone.)
    let holds = |layout: u32| {
        if wanted == 0 { matches!(layout, 0 | 18) } else { layout_holds(layout) & wanted == wanted }
    };
    let class = match said {
        Some(layout) if holds(layout) => classes[0],
        Some(layout) => {
            let mut other = stats::MOVED_OTHER.lock().unwrap_or_else(|e| e.into_inner());
            *other.get_or_insert_with(Default::default).entry((layout, wanted)).or_insert(0) += 1;
            classes[1]
        }
        None => classes[2],
    };
    let mut moved = stats::MOVED.lock().unwrap_or_else(|e| e.into_inner());
    moved.get_or_insert_with(Default::default).entry(site).or_insert([0; 7])[class as usize] += 1;
}

/// A host barrier call of site `site` was recorded into `list`.
#[cfg(feature = "diagnostics")]
pub(crate) fn recorded(list: &HostList, site: usize) {
    stats::add(site, 1);
    let mut marks = marks(list);
    marks.since_draw += 1;
    marks.calls += 1;
}

/// A barrier call of no site above was recorded into `list` (the title's
/// legacy barriers): for [`epochs`] only.
#[cfg(feature = "diagnostics")]
pub(crate) fn other_barrier(list: &HostList) {
    marks(list).calls += 1;
}

/// A title barrier call with an entry ordering execute-indirect after it,
/// or a sync 0x420, was recorded into `list`: for [`epochs`].
#[cfg(feature = "diagnostics")]
pub(crate) fn title_ordered_indirect(list: &HostList) {
    marks(list).ordering += 1;
}

/// The barrier calls of any kind recorded into `list` so far, and the
/// title's calls ordering execute-indirect ([`Marks`]): what
/// `crate::draw::State`'s count of unordered views compares.
#[cfg(feature = "diagnostics")]
pub(crate) fn epochs(list: &HostList) -> (u64, u64) {
    let marks = marks(list);
    (marks.calls, marks.ordering)
}

/// A draw into the target set `targets` (a key of its handles) is
/// recorded into `list`: the barrier calls recorded since the list's last
/// draw into the same set are counted (each may end a render pass that
/// the draws could have shared).
#[cfg(feature = "diagnostics")]
pub(crate) fn drawn(list: &HostList, targets: u64) {
    let mut marks = marks(list);
    if marks.targets == targets {
        stats::add(stats::BETWEEN_DRAWS, u64::from(marks.since_draw));
    }
    marks.targets = targets;
    marks.since_draw = 0;
}

/// What orders the record of an indirect execution of the title's own
/// record on the host (counted).
#[cfg(feature = "diagnostics")]
pub(crate) enum Execution {
    /// Unclamped, the record in an unordered access range bound earlier in
    /// its host list; whether a title barrier ordering execute-indirect
    /// stands after the last such bind.
    Bound(bool),
    /// Unclamped, the record bound as a UAV nowhere earlier in its host
    /// list (written in another list, or not by a shader).
    Elsewhere,
    /// Clamped (the clamp reads the record in a shader).
    Clamped,
}

/// An indirect execution of the title's record, `first` of its host list.
#[cfg(feature = "diagnostics")]
pub(crate) fn execution(e: Execution, first: bool) {
    stats::add(
        match e {
            Execution::Bound(true) => stats::INDIRECT_BOUND_ORDERED,
            Execution::Bound(false) => stats::INDIRECT_BOUND_OPEN,
            Execution::Elsewhere => stats::INDIRECT_ELSEWHERE,
            Execution::Clamped => stats::INDIRECT_CLAMPED,
        },
        1,
    );
    if first {
        stats::add(stats::INDIRECT_FIRST, 1);
    }
}

/// A command binding an unordered access view that a command which may
/// store bound earlier in its host list, with no barrier call between
/// (`indirect`: an indirect execution), counted.
#[cfg(feature = "diagnostics")]
pub(crate) fn unordered(indirect: bool) {
    stats::add(if indirect { stats::UNORDERED_INDIRECT } else { stats::UNORDERED_OTHER }, 1);
}

/// A pipeline sync of the title's: vt+0x418 (`cache`, a cache write-back
/// or invalidate) or vt+0x420 (a wait for earlier work), counted and noted.
#[cfg(feature = "diagnostics")]
pub(crate) fn sync_seen(list: &HostList, cache: bool, flags: u32, control: u32, recorded: &str) {
    stats::add(if cache { stats::SYNC_418 } else { stats::SYNC_420 }, 1);
    list.note_op(|| {
        format!(
            "pipeline sync {} flags {flags:#x} control {control:#x}: {recorded}",
            if cache { "0x418 (caches)" } else { "0x420 (wait for earlier work)" }
        )
    });
}

#[cfg(feature = "diagnostics")]
pub(crate) mod stats {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    use super::Global;

    pub(crate) const CALLS: usize = 0;
    pub(crate) const BUFFER_ENTRIES: usize = 1;
    pub(crate) const TEXTURE_ENTRIES: usize = 2;
    pub(crate) const PASSED: usize = 3;
    pub(crate) const DROPPED_BEFORE: usize = 4;
    pub(crate) const DROPPED_AFTER: usize = 5;
    pub(crate) const EMPTY_CALLS: usize = 6;
    pub(crate) const UNKNOWN_GROUPS: usize = 7;
    pub(crate) const UNKNOWN_VALUES: usize = 8;
    pub(crate) const CALLS_ORDERING_INDIRECT: usize = 9;
    pub(crate) const INDIRECT_FIRST: usize = 10;
    pub(crate) const INDIRECT_BOUND_ORDERED: usize = 11;
    pub(crate) const INDIRECT_BOUND_OPEN: usize = 12;
    pub(crate) const INDIRECT_ELSEWHERE: usize = 13;
    pub(crate) const INDIRECT_CLAMPED: usize = 14;
    pub(crate) const SITE_TITLE: usize = 15;
    pub(crate) const SITE_COPY_BEFORE: usize = 16;
    pub(crate) const SITE_COPY_BETWEEN: usize = 17;
    pub(crate) const SITE_COPY_AFTER: usize = 18;
    pub(crate) const SITE_DUMP: usize = 19;
    pub(crate) const SITE_SYNC: usize = 20;
    pub(crate) const BETWEEN_DRAWS: usize = 21;
    pub(crate) const SYNC_418: usize = 22;
    pub(crate) const SYNC_420: usize = 23;
    pub(crate) const SITE_CLAMP_AFTER: usize = 24;
    pub(crate) const UNORDERED_INDIRECT: usize = 25;
    pub(crate) const UNORDERED_OTHER: usize = 26;
    pub(crate) const ANY_ACCESS: usize = 27;
    pub(crate) const TEXTURES_PASSED: usize = 28;
    pub(crate) const TEXTURES_REFUSED: usize = 29;
    pub(crate) const BRACKETS: usize = 30;
    pub(crate) const TWINS_IN: usize = 31;
    pub(crate) const TWINS_OUT: usize = 32;
    pub(crate) const TWINS_NOT: usize = 33;
    const COUNTERS: usize = 34;

    static COUNT: [AtomicU64; COUNTERS] = [const { AtomicU64::new(0) }; COUNTERS];
    /// Entries by their four values (all read, kept or not).
    pub(crate) static PAIRS: Mutex<Option<HashMap<Global, u64>>> = Mutex::new(None);
    /// Buffer entries by the object they name.
    pub(crate) static OBJECTS: Mutex<Option<HashMap<usize, u64>>> = Mutex::new(None);

    pub(crate) fn add(c: usize, n: u64) {
        COUNT[c].fetch_add(n, Relaxed);
    }

    /// What the title's barriers said of a texture a command of the
    /// title's uses (`super::used`). The last one in the same list: left the
    /// whole texture in a layout that holds the use; in one that does not;
    /// named a range of its subresources. With none in the list yet, the
    /// last one of the lists submitted before it (`super::submitted`), the
    /// same three. Or no barrier of the title's in a list submitted before
    /// named the texture.
    #[derive(Clone, Copy)]
    pub(crate) enum Moved {
        Stated = 0,
        Other = 1,
        Ranged = 2,
        EarlierStated = 3,
        EarlierOther = 4,
        EarlierRanged = 5,
        Never = 6,
    }
    /// The uses by their place in the code and [`Moved`].
    pub(crate) static MOVED: Mutex<Option<HashMap<(&'static str, u32), [u64; 7]>>> = Mutex::new(None);
    /// Those of [`Moved::Other`] and [`Moved::EarlierOther`] by the
    /// title's layout and the host state the use needs.
    pub(crate) static MOVED_OTHER: Mutex<Option<HashMap<(u32, u32), u64>>> = Mutex::new(None);
    /// The textures a title barrier named in a list submitted so far, each
    /// with the layout the last one left the whole of it in (none: it named
    /// a range), in the order of submission. By the resource object's
    /// address: one made again at an address has what was said of the one
    /// before.
    pub(crate) static NAMED: Mutex<Option<HashMap<usize, Option<u32>>>> = Mutex::new(None);

    /// The barrier lines of the diagnostics report, per frame.
    pub(crate) fn report(frames: f64) {
        let c: Vec<f64> = COUNT.iter().map(|a| a.swap(0, Relaxed) as f64 / frames).collect();
        let pairs = PAIRS.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
        let objects = OBJECTS.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
        let mut objects: Vec<(usize, u64)> = objects.into_iter().collect();
        objects.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        let most = objects.first().map_or_else(
            || "none".to_owned(),
            |&(object, n)| {
                let size = crate::resource::buffer_bytes(object as crate::object::This)
                    .map_or_else(|| "not a title buffer now".to_owned(), |(_, size)| format!("{size:#x} bytes"));
                format!("{:.1} name the most-named object {object:#x} ({size})", n as f64 / frames)
            },
        );
        let others: u64 = objects.iter().skip(1).map(|&(_, n)| n).sum();
        tracing::debug!(
            "  title barriers per frame: {:.1} calls ({:.1} with nothing passed to the host, {:.1} with an entry \
             ordering execute-indirect after it); entries {:.1} buffer, {:.1} texture; of the buffer entries {:.1} \
             kept as global barriers ({:.1} of them given any access, their pair being none a global barrier takes), \
             dropped {:.1} with SyncBefore NONE and {:.1} with SyncAfter NONE; of the texture entries {:.1} passed as \
             texture barriers on their host textures and {:.1} not (the host refused the texture; must be 0); {:.1} \
             groups of an unknown type or count and {:.1} entries with a value outside the title's mappings, each \
             made a full barrier; of the buffer entries {most}, {:.1} name {} other objects",
            c[CALLS],
            c[EMPTY_CALLS],
            c[CALLS_ORDERING_INDIRECT],
            c[BUFFER_ENTRIES],
            c[TEXTURE_ENTRIES],
            c[PASSED],
            c[ANY_ACCESS],
            c[DROPPED_BEFORE],
            c[DROPPED_AFTER],
            c[TEXTURES_PASSED],
            c[TEXTURES_REFUSED],
            c[UNKNOWN_GROUPS],
            c[UNKNOWN_VALUES],
            others as f64 / frames,
            objects.len().saturating_sub(1),
        );
        tracing::debug!(
            "  the layer's own on title textures per frame: {:.1} subresource ranges taken to a copy layout and back at \
             a submission (uploads, the copy back, the capture, the present); at the title's barriers of depth \
             textures with a colour twin, {:.1} twins given what the depth texture holds (entering UNORDERED_ACCESS) \
             and {:.1} depth textures what the twin holds (leaving it), {:.1} not given (a range of a depth texture \
             with a stencil plane; must be 0)",
            c[BRACKETS],
            c[TWINS_IN],
            c[TWINS_OUT],
            c[TWINS_NOT],
        );
        {
            let moved = MOVED.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
            let other = MOVED_OTHER.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
            let mut sites: Vec<((&'static str, u32), [u64; 7])> = moved.into_iter().collect();
            sites.sort_by_key(|(_, n)| std::cmp::Reverse(n.iter().sum::<u64>()));
            let mut all = [0u64; 7];
            for (_, n) in &sites {
                for (a, n) in all.iter_mut().zip(n) {
                    *a += n;
                }
            }
            let per = |n: u64| n as f64 / frames;
            let row = |n: &[u64; 7]| {
                let n: Vec<String> = n.iter().map(|&n| format!("{:.1}", per(n))).collect();
                n.join(" / ")
            };
            let by_site: Vec<String> = sites
                .iter()
                .take(16)
                .map(|((file, line), n)| format!("{}:{line} {}", file.rsplit(['/', '\\']).next().unwrap_or(file), row(n)))
                .collect();
            let mut other: Vec<((u32, u32), u64)> = other.into_iter().collect();
            other.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
            let other: Vec<String> = other
                .iter()
                .take(8)
                .map(|((layout, wanted), n)| {
                    format!("layout {} for state {wanted:#x} {:.1}", super::layout_name(*layout), per(*n))
                })
                .collect();
            tracing::debug!(
                "  uses of title textures by the title's commands per frame (once a list and texture and kind of use), by \
                 what the title's barriers said of the texture (its last one in the same list left the whole texture \
                 in a layout that holds the use / in one that does not / named a range of it / none in the list yet, \
                 and the last one of the lists submitted before it left it in a layout that holds the use / in one \
                 that does not / named a range of it / no title barrier submitted before named it: a texture the \
                 title does not track, in the common layout): {} in all; by the use's place in the code: {}; those \
                 in a layout that does not hold the use (must be none): {}",
                row(&all),
                by_site.join("; "),
                if other.is_empty() { "none".to_owned() } else { other.join(", ") },
            );
        }
        let mut pairs: Vec<(Global, u64)> = pairs.into_iter().collect();
        pairs.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        let all = pairs.len();
        let top: Vec<String> =
            pairs.iter().take(10).map(|(g, n)| format!("{} {:.1}", g.text(), *n as f64 / frames)).collect();
        tracing::debug!(
            "  title barrier entries per frame by their values, the ten most frequent of {all}: {}",
            top.join(", ")
        );
        tracing::debug!(
            "  indirect executions of the title's own record per frame, by what orders the record: {:.1} unclamped \
             with the record in a UAV range bound earlier in its host list, {:.1} of them with a title barrier \
             ordering execute-indirect after the last such bind and {:.1} with none; {:.1} unclamped with the record \
             bound as a UAV nowhere earlier in its host list (written in another list or not by a shader: the dump's \
             scan places them); {:.1} clamped; {:.1} the first of their host list",
            c[INDIRECT_BOUND_ORDERED] + c[INDIRECT_BOUND_OPEN],
            c[INDIRECT_BOUND_ORDERED],
            c[INDIRECT_BOUND_OPEN],
            c[INDIRECT_ELSEWHERE],
            c[INDIRECT_CLAMPED],
            c[INDIRECT_FIRST],
        );
        tracing::debug!(
            "  commands per frame binding an unordered access view that a command which may store bound earlier in \
             the same host list, with no barrier call between: {:.1} indirect executions, {:.1} draws and dispatches \
             (views: textures by resource, buffers by title range, root views by address and set size, a table \
             entry's first view; views a program picks from the heap by index are not seen)",
            c[UNORDERED_INDIRECT],
            c[UNORDERED_OTHER],
        );
        tracing::debug!(
            "  host barrier calls per frame by site: {:.1} for the title's groups, {:.1} before, {:.1} between and \
             {:.1} after copies on the card, {:.1} before the dump's copies, {:.1} for pipeline syncs, {:.1} after a \
             clamp; {:.1} of these between \
             two draws of one target set in a host list (an upper bound on the render passes they end); pipeline \
             syncs seen: {:.1} 0x420, {:.1} 0x418",
            c[SITE_TITLE],
            c[SITE_COPY_BEFORE],
            c[SITE_COPY_BETWEEN],
            c[SITE_COPY_AFTER],
            c[SITE_DUMP],
            c[SITE_SYNC],
            c[SITE_CLAMP_AFTER],
            c[BETWEEN_DRAWS],
            c[SYNC_420],
            c[SYNC_418],
        );
    }
}

/// `D3D12_TEXTURE_BARRIER_FLAG_DISCARD`: prior subresource contents are
/// explicitly discarded by the barrier transition.
const TEXTURE_FLAG_DISCARD: u32 = 1;

/// Determines whether a depth texture's layout transition requires a colour
/// twin copy: `Some(true)` for `twin_in` (entering `UNORDERED_ACCESS` /
/// `DIRECT_QUEUE_UNORDERED_ACCESS`), `Some(false)` for `twin_out` (leaving
/// `UNORDERED_ACCESS` / `DIRECT_QUEUE_UNORDERED_ACCESS`), or `None` when
/// no copy is needed (same layout, `LAYOUT_UNDEFINED`, or R-253 `DISCARD`).
#[inline]
fn twin_copy_direction(layout: [u32; 2], flags: u32, hiz_opt: bool) -> Option<bool> {
    if hiz_opt && (flags & TEXTURE_FLAG_DISCARD != 0) {
        return None;
    }
    let [from, to] = layout;
    if is_uav_layout(to) && !is_uav_layout(from) && from != LAYOUT_UNDEFINED {
        Some(true)
    } else if is_uav_layout(from) && !is_uav_layout(to) && to != LAYOUT_UNDEFINED {
        Some(false)
    } else {
        None
    }
}

/// Returns true only when subresource range `cover` provably covers `sub`
/// (either whole-resource or exact match). Conservative for partial overlaps.
#[inline]
fn sub_covers(cover: [u32; 6], sub: [u32; 6]) -> bool {
    cover == WHOLE || cover == sub
}

/// R-367: returns the unique index in `textures` of a non-split `WHOLE`
/// barrier on `depth_raw` starting from `LAYOUT_COMMON` (and not transitioning
/// to `LAYOUT_UNDEFINED`) that can absorb `HostList::twin_out`'s
/// `DEPTH_STENCIL_WRITE -> COMMON` exit transition directly.
///
/// Refuses fusion when `twin_out_count != 1` (e.g. `LARP_HIZ_OPT=0` with
/// multiple `twin_out` entries on the same `at`), because fusing the first
/// `twin_out` would leave `depth` in `DEPTH_STENCIL_WRITE` when the second
/// `twin_out` expects `COMMON`.
fn find_fusable_twin_out_barrier(
    textures: &[Texture],
    depth_raw: *mut core::ffi::c_void,
    sub: [u32; 6],
    twin_out_count: usize,
) -> Option<usize> {
    if sub != WHOLE || twin_out_count != 1 {
        return None;
    }
    let mut found = None;
    for (idx, t) in textures.iter().enumerate() {
        if t.resource != depth_raw {
            continue;
        }
        if found.is_some() {
            return None;
        }
        if t.sub != WHOLE
            || t.flags != 0
            || is_split_texture(t)
            || t.layout[0] != LAYOUT_COMMON
            || t.layout[1] == LAYOUT_UNDEFINED
        {
            return None;
        }
        found = Some(idx);
    }
    found
}

/// R-367: rewrites a barrier whose `twin_out` left `depth` in
/// `LAYOUT_DEPTH_STENCIL_WRITE` (skipping the intermediate `-> COMMON` exit
/// barrier) so `record_barriers` transitions directly from
/// `DEPTH_STENCIL_WRITE` to `t.layout[1]`.
#[inline]
fn fuse_twin_out_exit_barrier(t: &mut Texture) {
    t.layout[0] = LAYOUT_DEPTH_STENCIL_WRITE;
    t.sync[0] = SYNC_DEPTH_STENCIL;
    t.access[0] = ACCESS_DEPTH_STENCIL_WRITE;
}

/// Pure R-253 / R-367 dead depth-twin copy elision pass over a single
/// `Barrier()` batch. Given queued twin copies `(to_twin, at, sub, tex_idx)`
/// and the batch's texture barriers `(at, layout, sub, flags)` in title order,
/// fills `keep` with a boolean keep mask (same length as `twins`), reusing
/// `keep`'s capacity with zero heap allocations after warmup.
///
/// Only elides provably dead copies (zero visual drift):
/// 1. Superseded by a later texture barrier in the same batch on the same
///    texture covering `sub` with `DISCARD` or `LAYOUT_UNDEFINED` before-layout.
/// 2. Superseded by a later duplicate twin copy of the same direction on the
///    same texture covering `sub` in the same batch.
/// 3. Cancelled by a same-batch `UAV -> X -> UAV` round-trip (`twin_out`
///    followed by `twin_in` on the exact same `(at, sub)` with no intervening
///    GPU commands).
/// 4. (R-367) Cancelled by a same-batch `X -> UAV -> X` round-trip (`twin_in`
///    followed by `twin_out` on the exact same `(at, sub)` with no intervening
///    GPU commands).
fn compute_twin_keep_mask_into(
    twins: &[(bool, usize, [u32; 6], usize)],
    barriers: &[(usize, [u32; 2], [u32; 6], u32)],
    r367_opt: bool,
    keep: &mut Vec<bool>,
) {
    keep.clear();
    keep.resize(twins.len(), true);
    // Rule 1: later barrier in the same batch discards/invalidates `sub`.
    for i in 0..twins.len() {
        let (_, at, sub, tex_idx) = twins[i];
        if barriers
            .iter()
            .skip(tex_idx + 1)
            .any(|&(b_at, b_layout, b_sub, b_flags)| {
                b_at == at
                    && sub_covers(b_sub, sub)
                    && (b_flags & TEXTURE_FLAG_DISCARD != 0 || b_layout[0] == LAYOUT_UNDEFINED)
            })
        {
            keep[i] = false;
        }
    }
    // Rules 3 & 4 (adjacent round-trip cancellation, run to fixed point BEFORE
    // Rule 2 so 3-entry sequences like `out_1, in_1, out_2` and `in_1, out_1, in_2`
    // preserve one net copy instead of cancelling all three):
    // - Rule 3: `UAV -> X -> UAV` (`twin_out` followed by `twin_in` on exact same `(at, sub)`).
    // - Rule 4 (R-367): `X -> UAV -> X` (`twin_in` followed by `twin_out` on exact same `(at, sub)`).
    // Only cancels an adjacent surviving pair with no intervening surviving copy
    // overlapping `(at, sub)`.
    loop {
        let mut changed = false;
        for i in 0..twins.len() {
            if !keep[i] {
                continue;
            }
            let (to_twin, at, sub, _) = twins[i];
            if to_twin && !r367_opt {
                continue;
            }
            let next = twins[i + 1..]
                .iter()
                .enumerate()
                .find(|&(r, &(_, k_at, k_sub, _))| {
                    keep[i + 1 + r] && k_at == at && !subresources_disjoint(k_sub, sub)
                })
                .map(|(r, &(k_to_twin, _, k_sub, _))| (i + 1 + r, k_to_twin, k_sub));
            if let Some((j, k_to_twin, k_sub)) = next
                && k_to_twin != to_twin
                && k_sub == sub
            {
                keep[i] = false;
                keep[j] = false;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Rule 2: later surviving duplicate copy of the same direction covering `sub`,
    // unless an intervening surviving opposite-direction copy overlaps `sub`.
    for i in 0..twins.len() {
        if !keep[i] {
            continue;
        }
        let (to_twin, at, sub, _) = twins[i];
        for (r, &(k_to_twin, k_at, k_sub, _)) in twins[i + 1..].iter().enumerate() {
            if !keep[i + 1 + r] || k_at != at {
                continue;
            }
            if k_to_twin != to_twin && !subresources_disjoint(k_sub, sub) {
                break;
            }
            if k_to_twin == to_twin && sub_covers(k_sub, sub) {
                keep[i] = false;
                break;
            }
        }
    }
}

#[cfg(test)]
fn compute_twin_keep_mask(
    twins: &[(bool, usize, [u32; 6], usize)],
    barriers: &[(usize, [u32; 2], [u32; 6], u32)],
) -> Vec<bool> {
    let mut keep = Vec::new();
    compute_twin_keep_mask_into(twins, barriers, true, &mut keep);
    keep
}

