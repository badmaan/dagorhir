//! `xg_xs.dll`: the console's texture layout library. Titles ask it which
//! swizzle mode a texture should use, how large it is, where each mip and
//! slice lies, and to copy linear data into tiled memory and back. Served
//! from `larp_formats::texture`.
//!
//! The title imports `XGCreateTextureComputer` and
//! `XGSuggestSwizzleMode` and calls these computer methods: Release (0x08),
//! the layout (0x10), copies into (0x40) and out of (0x48) a subresource,
//! and the 64 KiB tiling (0x50). The other slots log and fail.
#![allow(non_snake_case)]
// Title code passes pointers the real library would trust.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::cell::RefCell;
use std::ffi::OsStr;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use larp_formats::texture::{Dimension, Error, Layout, Swizzle, Texture, TextureDesc};

use super::xasync::{E_INVALIDARG, E_NOTIMPL};
use super::xgameruntime::{HRESULT, S_OK};
use crate::{HleModule, hle_export};

const E_FAIL: HRESULT = 0x8000_4005_u32 as i32;

/// `D3D12_RESOURCE_DESC`, whose layout field carries `0x100 | swizzle
/// mode` on the console (1 row major, 0 "pick one").
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ResourceDesc {
    pub dimension: u32,
    pub alignment: u64,
    pub width: u64,
    pub height: u32,
    pub depth_or_array: u16,
    pub mips: u16,
    pub format: u32,
    pub samples: u32,
    pub quality: u32,
    pub layout: u32,
    pub flags: u32,
}
const _: () = assert!(size_of::<ResourceDesc>() == 0x38);

const SWIZZLED: u32 = 0x100;
const ROW_MAJOR: u32 = 1;
const ALLOW_RENDER_TARGET: u32 = 1;
const ALLOW_DEPTH_STENCIL: u32 = 2;
const TEXTURE_1D: u32 = 2;
const TEXTURE_3D: u32 = 4;

/// The mode the console's library picks for a description: linear for 1D,
/// the XOR render and depth modes for targets, else 4 KiB standard
/// (`.ttpf` textures without a mode of their own use it).
///
/// shortcut: the rule of the library's older optimal-mode function (any
/// size, 2D, 3D and cubes alike); `XGSuggestSwizzleMode` itself is newer
/// than every copy we could check. Revisit if streamed textures come out
/// scrambled.
fn suggested(desc: &ResourceDesc) -> Swizzle {
    if desc.dimension == TEXTURE_1D {
        Swizzle::LINEAR
    } else if desc.flags & ALLOW_DEPTH_STENCIL != 0 {
        Swizzle::SW_64KB_Z_X
    } else if desc.flags & ALLOW_RENDER_TARGET != 0 {
        Swizzle::SW_64KB_R_X
    } else {
        Swizzle::SW_4KB_S
    }
}

/// `(desc, flags, out layout)`; the title passes flags 0 and puts the
/// result in the description's layout field.
pub extern "system" fn XGSuggestSwizzleMode(
    desc: *const ResourceDesc,
    _flags: u32,
    out: *mut u32,
) -> HRESULT {
    // SAFETY: the title passes a description and room for the layout
    // (either may be null).
    match unsafe { (desc.as_ref(), out.as_mut()) } {
        (Some(desc), Some(out)) => {
            *out = SWIZZLED | suggested(desc).0;
            S_OK
        }
        _ => E_INVALIDARG,
    }
}

/// Parses `LARP_XG_LOW01_OPT`: default ON (`1`), set `0` for A/B comparison.
fn parse_xg_low01_opt_env(val: Option<&OsStr>) -> bool {
    val.is_none_or(|v| v != "0")
}

/// Whether `LARP_XG_LOW01_OPT` is enabled (default ON).
#[inline]
fn xg_low01_opt_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        parse_xg_low01_opt_env(std::env::var_os("LARP_XG_LOW01_OPT").as_deref())
    })
}

const L1_SLOTS: usize = 64;
const L2_SHARDS: usize = 16;
const L2_SETS: usize = 32; // 16 * 32 * 2 = 1024 cached texture layouts
const MAX_POOL_COMPUTERS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct CacheKey {
    dimension: u32,
    width: u32,
    height: u32,
    depth_or_array: u16,
    mips: u16,
    format: u32,
    samples: u32,
    swizzle: u32,
    depth_stencil: bool,
}

impl CacheKey {
    #[inline]
    fn from_desc(desc: &ResourceDesc) -> Option<Self> {
        if !matches!(desc.dimension, TEXTURE_1D | 3 | TEXTURE_3D) {
            return None;
        }
        let width = u32::try_from(desc.width).ok()?;
        let swizzle = match desc.layout {
            0 => suggested(desc).0,
            ROW_MAJOR => Swizzle::LINEAR.0,
            l if l & !0xff == SWIZZLED => l & 0xff,
            _ => return None,
        };
        Some(Self {
            dimension: desc.dimension,
            width,
            height: desc.height,
            depth_or_array: desc.depth_or_array,
            mips: desc.mips,
            format: desc.format,
            samples: desc.samples.max(1),
            swizzle,
            depth_stencil: (desc.flags & ALLOW_DEPTH_STENCIL) != 0,
        })
    }

    #[inline]
    fn fast_hash(&self) -> u64 {
        let h = u64::from(self.width) | (u64::from(self.height) << 32);
        mix64(
            h ^ (u64::from(self.format)
                | (u64::from(self.swizzle) << 16)
                | (u64::from(self.dimension) << 24)
                | (u64::from(self.samples) << 28)
                | (u64::from(self.depth_or_array) << 32)
                | (u64::from(self.mips) << 48)
                | (u64::from(self.depth_stencil) << 63)),
        )
    }
}

#[inline]
fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

struct UniformPlan {
    chunk_size: usize,
    chunk_offsets: Vec<u32>,
    max_chunk_offset: usize,
    tail_run: Option<(usize, usize, usize)>,
}

enum MipCopyKind {
    Linear,
    Uniform(UniformPlan),
    General(Vec<(usize, usize, usize)>),
    Fallback,
}

struct MipCopyPlan {
    kind: MipCopyKind,
    is_tail: bool,
    bh_log2: u32,
    bh_mask: u32,
    bz_log2: u32,
    bz_mask: u32,
    block_log2: u32,
    blocks_per_row: usize,
    /// For non-tail mips: `y_in_block[y % bh]` relative to `m.offset`.
    /// For tail mips: `l.offset(mip, 0, y, 0)` (byte offset in slice).
    y_offsets: Vec<u32>,
    /// `z_in_block[z % bz]` relative to `z = 0` (`[0]` for thin layouts).
    z_offsets: Vec<u32>,
}

impl MipCopyPlan {
    fn fallback() -> Self {
        Self {
            kind: MipCopyKind::Fallback,
            is_tail: false,
            bh_log2: 0,
            bh_mask: 0,
            bz_log2: 0,
            bz_mask: 0,
            block_log2: 0,
            blocks_per_row: 0,
            y_offsets: Vec::new(),
            z_offsets: Vec::new(),
        }
    }

    fn build(l: &Layout, mip: u32) -> Self {
        if l.desc.swizzle == Swizzle::LINEAR {
            return Self {
                kind: MipCopyKind::Linear,
                is_tail: false,
                bh_log2: 0,
                bh_mask: 0,
                bz_log2: 0,
                bz_mask: 0,
                block_log2: 0,
                blocks_per_row: 0,
                y_offsets: Vec::new(),
                z_offsets: Vec::new(),
            };
        }
        let Some(m) = l.mips.get(mip as usize) else {
            return Self::fallback();
        };
        if !l.addressable() {
            return Self::fallback();
        }
        let [bw, bh, bz] = l.block;
        if !bw.is_power_of_two()
            || !bh.is_power_of_two()
            || !bz.is_power_of_two()
            || !l.alignment.is_power_of_two()
        {
            return Self::fallback();
        }
        let Ok(o0) = l.offset(mip, 0, 0, 0) else {
            return Self::fallback();
        };
        let is_tail = m.tail.is_some();
        let y_count = if is_tail { m.height } else { bh.min(m.height) };
        let mut y_offsets = Vec::with_capacity(y_count as usize);
        for y in 0..y_count {
            let Ok(oy) = l.offset(mip, 0, y, 0) else {
                return Self::fallback();
            };
            let rel = if is_tail {
                oy
            } else {
                let Some(diff) = oy.checked_sub(m.offset) else {
                    return Self::fallback();
                };
                diff
            };
            let Ok(rel32) = u32::try_from(rel) else {
                return Self::fallback();
            };
            y_offsets.push(rel32);
        }

        let z_count = if l.thick { bz.min(m.depth) } else { 1 };
        let mut z_offsets = Vec::with_capacity(z_count as usize);
        for z in 0..z_count {
            let Ok(oz) = l.offset(mip, 0, 0, z) else {
                return Self::fallback();
            };
            let Some(diff) = oz.checked_sub(o0) else {
                return Self::fallback();
            };
            let Ok(diff32) = u32::try_from(diff) else {
                return Self::fallback();
            };
            z_offsets.push(diff32);
        }

        let n = l.desc.element_bytes as usize;
        let bytes = m.width as usize * n;
        let mut runs: Vec<(usize, usize, usize)> = Vec::new();
        let mut first_linear = 0usize;
        let mut first_tiled = 0usize;
        for x in 1..m.width {
            let Ok(ox) = l.offset(mip, x, 0, 0) else {
                return Self::fallback();
            };
            let Some(delta) = ox.checked_sub(o0) else {
                return Self::fallback();
            };
            let offset = delta as usize;
            let at = x as usize * n;
            if offset != first_tiled + (at - first_linear) {
                runs.push((first_tiled, first_linear, at - first_linear));
                first_tiled = offset;
                first_linear = at;
            }
        }
        runs.push((first_tiled, first_linear, bytes - first_linear));

        let (body, last_slice) = runs.split_at(runs.len().saturating_sub(1));
        let candidate = body
            .first()
            .or_else(|| last_slice.first())
            .map(|r| r.2)
            .filter(|&sz| matches!(sz, 4 | 8 | 16 | 32 | 64));

        let kind = if let Some(sz) = candidate {
            let row_aligned = l.slice_size.is_multiple_of(sz as u64)
                && (is_tail || m.offset.is_multiple_of(sz as u64))
                && l.alignment.is_multiple_of(sz as u64)
                && y_offsets.iter().all(|&y| (y as usize).is_multiple_of(sz))
                && z_offsets.iter().all(|&z| (z as usize).is_multiple_of(sz));
            let body_ok = body
                .iter()
                .all(|&(off, _, len)| len == sz && off.is_multiple_of(sz));
            if row_aligned && body_ok {
                let last_run = last_slice.first().copied();
                let include_last = matches!(
                    last_run,
                    Some((off, _, len)) if len == sz && off.is_multiple_of(sz)
                );
                let uniform_count = body.len() + usize::from(include_last);
                if uniform_count > 0 {
                    let mut chunk_offsets = Vec::with_capacity(uniform_count);
                    let mut max_chunk_offset = 0usize;
                    let mut ok = true;
                    for &(off, _, _) in &runs[..uniform_count] {
                        let idx = off / sz;
                        if let Ok(idx32) = u32::try_from(idx) {
                            chunk_offsets.push(idx32);
                            max_chunk_offset = max_chunk_offset.max(idx);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        MipCopyKind::Uniform(UniformPlan {
                            chunk_size: sz,
                            chunk_offsets,
                            max_chunk_offset,
                            tail_run: if include_last { None } else { last_run },
                        })
                    } else {
                        MipCopyKind::General(runs)
                    }
                } else {
                    MipCopyKind::General(runs)
                }
            } else {
                MipCopyKind::General(runs)
            }
        } else {
            MipCopyKind::General(runs)
        };

        Self {
            kind,
            is_tail,
            bh_log2: bh.trailing_zeros(),
            bh_mask: bh - 1,
            bz_log2: bz.trailing_zeros(),
            bz_mask: bz - 1,
            block_log2: l.alignment.trailing_zeros(),
            blocks_per_row: (m.pitch / bw) as usize,
            y_offsets,
            z_offsets,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn execute<const DETILE: bool>(
        &self,
        l: &Layout,
        src: &[u8],
        dst: &mut [u8],
        mip: u32,
        slice: u32,
        row_pitch: usize,
        depth_pitch: usize,
    ) -> Result<(), Error> {
        if matches!(self.kind, MipCopyKind::Fallback) {
            return if DETILE {
                l.detile(src, mip, slice, dst, row_pitch, depth_pitch)
            } else {
                l.tile(dst, mip, slice, src, row_pitch, depth_pitch)
            };
        }
        let m = l.mips.get(mip as usize).ok_or(Error::Invalid)?;
        let depth = m.depth;
        let first = if l.desc.dimension == Dimension::Tex3d {
            if slice != 0 {
                return Err(Error::Invalid);
            }
            0
        } else {
            slice
        };
        if first >= l.slices {
            return Err(Error::Invalid);
        }
        if !l.addressable() {
            return Err(Error::Unsupported);
        }
        let n = l.desc.element_bytes as usize;
        let bytes = m.width as usize * n;
        let need = (depth as usize - 1)
            .checked_mul(depth_pitch)
            .zip((m.height as usize - 1).checked_mul(row_pitch))
            .and_then(|(depth_offset, row_offset)| depth_offset.checked_add(row_offset))
            .and_then(|offset| offset.checked_add(bytes))
            .ok_or(Error::TooSmall)?;
        let (tiled_len, linear_len) = if DETILE {
            (src.len(), dst.len())
        } else {
            (dst.len(), src.len())
        };
        if tiled_len < l.bytes_from(mip) as usize || linear_len < need || row_pitch < bytes {
            return Err(Error::TooSmall);
        }

        match &self.kind {
            MipCopyKind::Linear => {
                let tiled_row_stride = m.pitch as usize * n;
                let contiguous_slice = row_pitch == tiled_row_stride && bytes == tiled_row_stride;
                let slice_bytes = m.height as usize * bytes;
                for z in 0..depth {
                    let s = first + z;
                    let base = (u64::from(s) * l.slice_size + m.offset) as usize;
                    let linear_base = z as usize * depth_pitch;
                    if contiguous_slice {
                        copy_run::<DETILE>(src, dst, base, linear_base, slice_bytes);
                    } else {
                        for y in 0..m.height {
                            let tiled_row = base + y as usize * tiled_row_stride;
                            let linear_row = linear_base + y as usize * row_pitch;
                            copy_run::<DETILE>(src, dst, tiled_row, linear_row, bytes);
                        }
                    }
                }
                Ok(())
            }
            MipCopyKind::Uniform(u) => {
                let m_base = if self.is_tail { 0usize } else { m.offset as usize };
                for z in 0..depth {
                    let (s, inner) = if l.thick {
                        ((first + z) >> self.bz_log2, (first + z) & self.bz_mask)
                    } else {
                        (first + z, 0)
                    };
                    let slice_base = (u64::from(s) * l.slice_size) as usize + m_base;
                    let z_off = self.z_offsets[inner as usize] as usize;
                    let linear_slice_base = z as usize * depth_pitch;
                    for y in 0..m.height {
                        let linear_row = linear_slice_base + y as usize * row_pitch;
                        let tiled_row = if self.is_tail {
                            slice_base + self.y_offsets[y as usize] as usize + z_off
                        } else {
                            let row_block = ((y >> self.bh_log2) as usize) * self.blocks_per_row;
                            slice_base
                                + (row_block << self.block_log2)
                                + self.y_offsets[(y & self.bh_mask) as usize] as usize
                                + z_off
                        };
                        let ok = match u.chunk_size {
                            4 => copy_uniform_chunks::<4, DETILE>(
                                src,
                                dst,
                                &u.chunk_offsets,
                                u.max_chunk_offset,
                                tiled_row,
                                linear_row,
                            ),
                            8 => copy_uniform_chunks::<8, DETILE>(
                                src,
                                dst,
                                &u.chunk_offsets,
                                u.max_chunk_offset,
                                tiled_row,
                                linear_row,
                            ),
                            16 => copy_uniform_chunks::<16, DETILE>(
                                src,
                                dst,
                                &u.chunk_offsets,
                                u.max_chunk_offset,
                                tiled_row,
                                linear_row,
                            ),
                            32 => copy_uniform_chunks::<32, DETILE>(
                                src,
                                dst,
                                &u.chunk_offsets,
                                u.max_chunk_offset,
                                tiled_row,
                                linear_row,
                            ),
                            64 => copy_uniform_chunks::<64, DETILE>(
                                src,
                                dst,
                                &u.chunk_offsets,
                                u.max_chunk_offset,
                                tiled_row,
                                linear_row,
                            ),
                            _ => false,
                        };
                        if !ok {
                            return Err(Error::TooSmall);
                        }
                        if let Some((tiled_off, linear_off, len)) = u.tail_run {
                            copy_run::<DETILE>(
                                src,
                                dst,
                                tiled_row + tiled_off,
                                linear_row + linear_off,
                                len,
                            );
                        }
                    }
                }
                Ok(())
            }
            MipCopyKind::General(runs) => {
                let m_base = if self.is_tail { 0usize } else { m.offset as usize };
                for z in 0..depth {
                    let (s, inner) = if l.thick {
                        ((first + z) >> self.bz_log2, (first + z) & self.bz_mask)
                    } else {
                        (first + z, 0)
                    };
                    let slice_base = (u64::from(s) * l.slice_size) as usize + m_base;
                    let z_off = self.z_offsets[inner as usize] as usize;
                    let linear_slice_base = z as usize * depth_pitch;
                    for y in 0..m.height {
                        let linear_row = linear_slice_base + y as usize * row_pitch;
                        let tiled_row = if self.is_tail {
                            slice_base + self.y_offsets[y as usize] as usize + z_off
                        } else {
                            let row_block = ((y >> self.bh_log2) as usize) * self.blocks_per_row;
                            slice_base
                                + (row_block << self.block_log2)
                                + self.y_offsets[(y & self.bh_mask) as usize] as usize
                                + z_off
                        };
                        for &(tiled_off, linear_off, len) in runs {
                            copy_run::<DETILE>(
                                src,
                                dst,
                                tiled_row + tiled_off,
                                linear_row + linear_off,
                                len,
                            );
                        }
                    }
                }
                Ok(())
            }
            MipCopyKind::Fallback => unreachable!(),
        }
    }
}

#[inline]
fn copy_run<const DETILE: bool>(
    src: &[u8],
    dst: &mut [u8],
    tiled: usize,
    linear: usize,
    len: usize,
) {
    let (from, to) = if DETILE {
        (tiled, linear)
    } else {
        (linear, tiled)
    };
    dst[to..][..len].copy_from_slice(&src[from..][..len]);
}

#[inline]
fn copy_uniform_chunks<const N: usize, const DETILE: bool>(
    src: &[u8],
    dst: &mut [u8],
    chunk_offsets: &[u32],
    max_chunk_offset: usize,
    tiled_row: usize,
    linear_row: usize,
) -> bool {
    let tiled_row_chunk = tiled_row / N;
    let count = chunk_offsets.len();
    let Some(linear_bytes) = count.checked_mul(N) else {
        return false;
    };
    let Some(linear_end) = linear_row.checked_add(linear_bytes) else {
        return false;
    };
    if DETILE {
        let tiled_chunks = src.as_chunks::<N>().0;
        if tiled_row_chunk
            .checked_add(max_chunk_offset)
            .is_none_or(|end| end >= tiled_chunks.len())
        {
            return false;
        }
        let Some(linear_slice) = dst.get_mut(linear_row..linear_end) else {
            return false;
        };
        let linear_chunks = linear_slice.as_chunks_mut::<N>().0;
        // SAFETY: `tiled_row_chunk + max_chunk_offset < tiled_chunks.len()`, so every
        // `tiled_row_chunk + off` for `off in chunk_offsets` is in bounds of `tiled_chunks`.
        // `linear_chunks.len() == count == chunk_offsets.len()`.
        unsafe {
            let tiled_base = tiled_chunks.as_ptr().add(tiled_row_chunk);
            let linear_ptr = linear_chunks.as_mut_ptr();
            let mut i = 0;
            while i + 4 <= count {
                let o0 = *chunk_offsets.get_unchecked(i) as usize;
                let o1 = *chunk_offsets.get_unchecked(i + 1) as usize;
                let o2 = *chunk_offsets.get_unchecked(i + 2) as usize;
                let o3 = *chunk_offsets.get_unchecked(i + 3) as usize;
                *linear_ptr.add(i) = *tiled_base.add(o0);
                *linear_ptr.add(i + 1) = *tiled_base.add(o1);
                *linear_ptr.add(i + 2) = *tiled_base.add(o2);
                *linear_ptr.add(i + 3) = *tiled_base.add(o3);
                i += 4;
            }
            while i < count {
                let o = *chunk_offsets.get_unchecked(i) as usize;
                *linear_ptr.add(i) = *tiled_base.add(o);
                i += 1;
            }
        }
    } else {
        let tiled_chunks = dst.as_chunks_mut::<N>().0;
        if tiled_row_chunk
            .checked_add(max_chunk_offset)
            .is_none_or(|end| end >= tiled_chunks.len())
        {
            return false;
        }
        let Some(linear_slice) = src.get(linear_row..linear_end) else {
            return false;
        };
        let linear_chunks = linear_slice.as_chunks::<N>().0;
        // SAFETY: `tiled_row_chunk + max_chunk_offset < tiled_chunks.len()`, so every
        // `tiled_row_chunk + off` for `off in chunk_offsets` is in bounds of `tiled_chunks`.
        // `linear_chunks.len() == count == chunk_offsets.len()`.
        unsafe {
            let tiled_base = tiled_chunks.as_mut_ptr().add(tiled_row_chunk);
            let linear_ptr = linear_chunks.as_ptr();
            let mut i = 0;
            while i + 4 <= count {
                let o0 = *chunk_offsets.get_unchecked(i) as usize;
                let o1 = *chunk_offsets.get_unchecked(i + 1) as usize;
                let o2 = *chunk_offsets.get_unchecked(i + 2) as usize;
                let o3 = *chunk_offsets.get_unchecked(i + 3) as usize;
                *tiled_base.add(o0) = *linear_ptr.add(i);
                *tiled_base.add(o1) = *linear_ptr.add(i + 1);
                *tiled_base.add(o2) = *linear_ptr.add(i + 2);
                *tiled_base.add(o3) = *linear_ptr.add(i + 3);
                i += 4;
            }
            while i < count {
                let o = *chunk_offsets.get_unchecked(i) as usize;
                *tiled_base.add(o) = *linear_ptr.add(i);
                i += 1;
            }
        }
    }
    true
}

struct PlanePlan {
    mips: Vec<OnceLock<MipCopyPlan>>,
}

struct CachedTexture {
    texture: Texture,
    mips: u32,
    layout_out: LayoutOut,
    planes: Vec<PlanePlan>,
}

struct L2Set {
    ways: [Option<(CacheKey, Arc<CachedTexture>)>; 2],
    next_evict: u8,
}

impl L2Set {
    const fn empty() -> Self {
        Self {
            ways: [None, None],
            next_evict: 0,
        }
    }
}

struct L2Shard {
    sets: [L2Set; L2_SETS],
}

impl L2Shard {
    const fn new() -> Self {
        Self {
            sets: [const { L2Set::empty() }; L2_SETS],
        }
    }
}

static L2_CACHE: [RwLock<L2Shard>; L2_SHARDS] = [const { RwLock::new(L2Shard::new()) }; L2_SHARDS];

thread_local! {
    static L1_CACHE: RefCell<Box<[Option<(CacheKey, Arc<CachedTexture>)>; L1_SLOTS]>> =
        RefCell::new(Box::new([const { None }; L1_SLOTS]));
    static COMPUTER_POOL: RefCell<Vec<Box<Computer>>> = const { RefCell::new(Vec::new()) };
}

fn lookup_or_create_cached(desc: &ResourceDesc) -> Option<Arc<CachedTexture>> {
    let key = CacheKey::from_desc(desc)?;
    let hash = key.fast_hash();
    let l1_slot = (hash as usize) & (L1_SLOTS - 1);

    if let Ok(Some(hit)) = L1_CACHE.try_with(|cell| {
        let cache = cell.borrow();
        cache[l1_slot]
            .as_ref()
            .filter(|(k, _)| *k == key)
            .map(|(_, v)| Arc::clone(v))
    }) {
        return Some(hit);
    }

    let shard_idx = ((hash >> 6) as usize) & (L2_SHARDS - 1);
    let set_idx = ((hash >> 10) as usize) & (L2_SETS - 1);
    let l2_hit = {
        let shard = L2_CACHE[shard_idx].read().unwrap_or_else(|e| e.into_inner());
        shard.sets[set_idx]
            .ways
            .iter()
            .flatten()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| Arc::clone(v))
    };
    if let Some(entry) = l2_hit {
        let _ = L1_CACHE.try_with(|cell| {
            cell.borrow_mut()[l1_slot] = Some((key, Arc::clone(&entry)));
        });
        return Some(entry);
    }

    let texture = texture(desc)?;
    let mips = texture.planes[0].layout.mips.len() as u32;
    let layout_out = build_layout_out(desc, &texture, mips);
    let planes = texture
        .planes
        .iter()
        .map(|p| PlanePlan {
            mips: (0..p.layout.mips.len()).map(|_| OnceLock::new()).collect(),
        })
        .collect();
    let entry = Arc::new(CachedTexture {
        texture,
        mips,
        layout_out,
        planes,
    });

    let stored = {
        let mut shard = L2_CACHE[shard_idx]
            .write()
            .unwrap_or_else(|e| e.into_inner());
        let set = &mut shard.sets[set_idx];
        if let Some(existing) = set
            .ways
            .iter()
            .flatten()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| Arc::clone(v))
        {
            existing
        } else {
            let slot = if set.ways[0].is_none() {
                0
            } else if set.ways[1].is_none() {
                1
            } else {
                let victim = (set.next_evict & 1) as usize;
                set.next_evict ^= 1;
                victim
            };
            set.ways[slot] = Some((key, Arc::clone(&entry)));
            entry
        }
    };

    let _ = L1_CACHE.try_with(|cell| {
        cell.borrow_mut()[l1_slot] = Some((key, Arc::clone(&stored)));
    });
    Some(stored)
}

enum ComputerBacking {
    Owned(Texture),
    Shared(Arc<CachedTexture>),
}

#[repr(C)]
pub struct Computer {
    vtable: &'static Vtable,
    refs: AtomicU32,
    desc: ResourceDesc,
    mips: u32,
    backing: Option<ComputerBacking>,
}

impl Computer {
    #[inline]
    fn texture(&self) -> &Texture {
        match self.backing.as_ref().expect("live Computer has backing") {
            ComputerBacking::Owned(t) => t,
            ComputerBacking::Shared(s) => &s.texture,
        }
    }

    #[inline]
    fn shared(&self) -> Option<&CachedTexture> {
        match self.backing.as_ref() {
            Some(ComputerBacking::Shared(s)) => Some(s),
            _ => None,
        }
    }
}

fn alloc_computer(
    desc: ResourceDesc,
    mips: u32,
    backing: ComputerBacking,
    use_pool: bool,
) -> This {
    if use_pool {
        let recycled = COMPUTER_POOL
            .try_with(|pool| pool.borrow_mut().pop())
            .ok()
            .flatten();
        if let Some(mut boxed) = recycled {
            boxed.vtable = &VTABLE;
            boxed.refs.store(1, Ordering::Relaxed);
            boxed.desc = desc;
            boxed.mips = mips;
            boxed.backing = Some(backing);
            return Box::into_raw(boxed);
        }
    }
    let computer = Box::new(Computer {
        vtable: &VTABLE,
        refs: AtomicU32::new(1),
        desc,
        mips,
        backing: Some(backing),
    });
    Box::into_raw(computer)
}

type This = *mut Computer;

fn computer<'a>(this: This) -> &'a Computer {
    // SAFETY: called from computer methods only.
    unsafe { &*this }
}

static WARN_LIMITER: crate::low01::LogRateLimiter =
    crate::low01::LogRateLimiter::new(1000, 8);

#[inline]
fn allow_warn() -> Option<u64> {
    if !crate::low01::thread_veh_low01_opt_enabled() {
        Some(0)
    } else {
        WARN_LIMITER.try_acquire()
    }
}

fn create_texture_computer_impl(desc: &ResourceDesc, use_opt: bool) -> Result<This, HRESULT> {
    if use_opt {
        let Some(shared) = lookup_or_create_cached(desc) else {
            if let Some(suppressed) = allow_warn() {
                if suppressed > 0 {
                    tracing::warn!(?desc, suppressed, "texture computer: no layout for the description");
                } else {
                    tracing::warn!(?desc, "texture computer: no layout for the description");
                }
            }
            return Err(E_INVALIDARG);
        };
        tracing::trace!(
            width = desc.width,
            height = desc.height,
            format = desc.format,
            layout = format_args!("{:#x}", desc.layout),
            size = shared.texture.size,
            "texture computer: made (cached)"
        );
        let mips = shared.mips;
        return Ok(alloc_computer(
            *desc,
            mips,
            ComputerBacking::Shared(shared),
            true,
        ));
    }
    let Some(texture) = texture(desc) else {
        if let Some(suppressed) = allow_warn() {
            if suppressed > 0 {
                tracing::warn!(?desc, suppressed, "texture computer: no layout for the description");
            } else {
                tracing::warn!(?desc, "texture computer: no layout for the description");
            }
        }
        return Err(E_INVALIDARG);
    };
    tracing::trace!(
        width = desc.width,
        height = desc.height,
        format = desc.format,
        layout = format_args!("{:#x}", desc.layout),
        size = texture.size,
        "texture computer: made"
    );
    let mips = texture.planes[0].layout.mips.len() as u32;
    Ok(alloc_computer(
        *desc,
        mips,
        ComputerBacking::Owned(texture),
        false,
    ))
}

pub extern "system" fn XGCreateTextureComputer(
    desc: *const ResourceDesc,
    out: *mut This,
) -> HRESULT {
    // SAFETY: the title passes a description and room for a pointer.
    let (Some(&desc), false) = (unsafe { desc.as_ref() }, out.is_null()) else {
        return E_INVALIDARG;
    };
    match create_texture_computer_impl(&desc, xg_low01_opt_enabled()) {
        Ok(ptr) => {
            // SAFETY: checked non-null.
            unsafe { out.write(ptr) };
            S_OK
        }
        Err(hr) => hr,
    }
}

fn texture(desc: &ResourceDesc) -> Option<Texture> {
    let dimension = match desc.dimension {
        TEXTURE_1D => Dimension::Tex1d,
        3 => Dimension::Tex2d,
        TEXTURE_3D => Dimension::Tex3d,
        _ => return None,
    };
    let swizzle = match desc.layout {
        0 => suggested(desc),
        ROW_MAJOR => Swizzle::LINEAR,
        l if l & !0xff == SWIZZLED => Swizzle(l & 0xff),
        _ => return None,
    };
    let texture = Texture::new(&TextureDesc {
        dimension,
        width: u32::try_from(desc.width).ok()?,
        height: desc.height,
        depth_or_array: u32::from(desc.depth_or_array),
        mips: u32::from(desc.mips),
        format: desc.format,
        samples: desc.samples.max(1),
        swizzle,
    })
    .ok()?;
    // The layout struct has room for 15 mips.
    (texture.planes[0].layout.mips.len() <= MIPS).then_some(texture)
}

const MIPS: usize = 15;

/// One mip in the layout the title reads (offsets 0x00, 0x08, 0x10 and
/// 0x1c are read by the title; the rest follow the library's
/// older public shape).
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct MipOut {
    pub size: u64,
    pub offset: u64,
    pub slice_size: u64,
    pub pitch_texels: u32,
    pub pitch_bytes: u32,
    pub alignment: u32,
    /// Width, height in elements, depth or array size.
    pub padded: [u32; 3],
    pub elements: [u32; 2],
    pub texels: [u32; 2],
    pub depth_or_array: u32,
    pub samples: u32,
    pub swizzle: u32,
    pub bank_rotation: [u64; 2],
    pub slice_depth: u32,
    pub in_tail: u32,
    /// Where a tail mip starts in elements: x bits 0-10, y 11-21.
    pub tail_position: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PlaneOut {
    /// 1 data, 7 depth, 8 stencil (metadata planes are not made).
    pub usage: u32,
    pub size: u64,
    pub slice_size: u64,
    pub offset: u64,
    pub alignment: u64,
    pub element_bytes: u32,
    pub standard_mips: u32,
    pub tail_mips: u32,
    pub mips: [MipOut; MIPS],
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LayoutOut {
    pub size: u64,
    pub alignment: u64,
    pub mips: u32,
    pub planes: u32,
    pub plane: [PlaneOut; 4],
    pub dimension: u32,
}
const _: () = assert!(size_of::<MipOut>() == 0x70);
const _: () = assert!(size_of::<PlaneOut>() == 0x6c8);
const _: () = assert!(size_of::<LayoutOut>() == 0x1b40);

/// The mode a tail mip is reported in: the 256-byte one of its kind (3 for
/// the render kind, which GFX10 lacks), the depth mode itself.
fn tail_swizzle(swizzle: Swizzle) -> u32 {
    match swizzle.0 {
        2 | 6 | 10 | 18 | 22 | 26 => Swizzle::SW_256B_D.0,
        23 | 27 => 3,
        24 => swizzle.0,
        _ => Swizzle::SW_256B_S.0,
    }
}

fn mip_out(desc: &ResourceDesc, l: &Layout, i: usize) -> MipOut {
    let m = &l.mips[i];
    let bpe = u64::from(l.desc.element_bytes);
    let block = l.desc.block;
    let three_d = desc.dimension == TEXTURE_3D;
    let array = u32::from(desc.depth_or_array).max(1);
    let mut out = MipOut {
        pitch_texels: m.pitch * block,
        pitch_bytes: m.pitch * l.desc.element_bytes,
        padded: [m.pitch, m.rows, if three_d { m.depth_pitch } else { array }],
        elements: [m.width, m.height],
        texels: [((desc.width >> i) as u32).max(1), (desc.height >> i).max(1)],
        depth_or_array: if three_d { m.depth } else { array },
        samples: l.desc.samples,
        slice_depth: l.block[2],
        ..MipOut::default()
    };
    let slice = u64::from(m.pitch) * u64::from(m.rows) * bpe;
    let depth = u64::from(if three_d { m.depth_pitch } else { 1 });
    match m.tail {
        None => {
            out.offset = m.offset;
            out.slice_size = slice * u64::from(l.desc.samples);
            out.size = out.slice_size * depth;
            out.alignment = l.alignment as u32;
            out.swizzle = l.desc.swizzle.0;
        }
        Some(t) => {
            out.in_tail = 1;
            out.alignment = 256;
            out.swizzle = tail_swizzle(l.desc.swizzle);
            if l.thick {
                // A 3D tail mip is placed by position, not by offset.
                out.slice_size = l.alignment / u64::from(l.block[2]);
                out.tail_position = t.x | t.y << 11;
            } else {
                out.offset = u64::from(t.offset);
                out.slice_size = slice;
            }
            out.size = out.slice_size * depth;
        }
    }
    out
}

extern "system" fn add_ref(this: This) -> u32 {
    computer(this).refs.fetch_add(1, Ordering::Relaxed) + 1
}

extern "system" fn release(this: This) -> u32 {
    let left = computer(this).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if left == 0 {
        // SAFETY: made by `Box::into_raw` in `XGCreateTextureComputer`; the
        // last reference is gone.
        let mut boxed = unsafe { Box::from_raw(this) };
        if matches!(boxed.backing, Some(ComputerBacking::Shared(_))) {
            boxed.backing = None;
            let _ = COMPUTER_POOL.try_with(|pool| {
                let mut pool = pool.borrow_mut();
                if pool.len() < MAX_POOL_COMPUTERS {
                    pool.push(boxed);
                }
            });
        }
    }
    left
}

fn fill_layout_out(desc: &ResourceDesc, texture: &Texture, mips: u32, out: &mut LayoutOut) {
    out.size = texture.size;
    out.alignment = texture.alignment;
    out.mips = mips;
    out.planes = texture.planes.len() as u32;
    out.dimension = desc.dimension;
    // The library calls a depth plane "depth" only beside stencil or
    // without mips.
    let depth =
        desc.flags & ALLOW_DEPTH_STENCIL != 0 && (texture.planes.len() > 1 || mips == 1);
    for (plane, p) in out.plane.iter_mut().zip(&texture.planes) {
        let l = &p.layout;
        plane.usage = match (p.stencil, depth) {
            (true, _) => 8,
            (false, true) => 7,
            (false, false) => 1,
        };
        plane.size = l.size;
        plane.slice_size = l.slice_size;
        plane.offset = p.offset;
        plane.alignment = l.alignment;
        plane.element_bytes = l.desc.element_bytes;
        plane.standard_mips = l.first_tail_mip;
        plane.tail_mips = mips - l.first_tail_mip;
        for (i, mip) in plane.mips.iter_mut().take(l.mips.len()).enumerate() {
            *mip = mip_out(desc, l, i);
        }
    }
}

fn build_layout_out(desc: &ResourceDesc, texture: &Texture, mips: u32) -> LayoutOut {
    let mut uninit = MaybeUninit::<LayoutOut>::zeroed();
    // SAFETY: `LayoutOut` is `#[repr(C)]` plain data; all-zero bytes are valid.
    let out = unsafe { uninit.assume_init_mut() };
    fill_layout_out(desc, texture, mips, out);
    // SAFETY: initialized above.
    unsafe { uninit.assume_init() }
}

extern "system" fn layout(this: This, out: *mut LayoutOut) -> HRESULT {
    if out.is_null() {
        return E_INVALIDARG;
    }
    let c = computer(this);
    if let Some(shared) = c.shared() {
        // SAFETY: `out` is non-null and valid for a `LayoutOut` write;
        // `shared.layout_out` has zeroed padding matching `write_bytes(0, 1)`.
        unsafe {
            std::ptr::copy_nonoverlapping(&shared.layout_out, out, 1);
        }
        return S_OK;
    }
    // SAFETY: the title passes room for the layout; every field is plain
    // data, so zeroes are a valid start.
    let out = unsafe {
        out.write_bytes(0, 1);
        &mut *out
    };
    fill_layout_out(&c.desc, c.texture(), c.mips, out);
    S_OK
}

/// The plane, its mip and array slice for a subresource index, and the
/// tiled bytes and the linear bytes the copy touches.
struct CopyArgs<'a> {
    layout: &'a Layout,
    mip: u32,
    slice: u32,
    tiled: usize,
    linear: usize,
}

fn copy_args(
    c: &Computer,
    plane: u32,
    subresource: u32,
    row: u32,
    depth: u32,
) -> Option<CopyArgs<'_>> {
    let p = c.texture().planes.get(plane as usize)?;
    let l = &p.layout;
    let (mip, slice) = (subresource % c.mips, subresource / c.mips);
    let m = l.mips.get(mip as usize)?;
    let bytes = m.width as usize * l.desc.element_bytes as usize;
    let depths = l.subresource_depth(mip) as usize;
    let linear = (depths - 1) * depth as usize + (m.height as usize - 1) * row as usize + bytes;
    Some(CopyArgs {
        layout: l,
        mip,
        slice,
        tiled: (p.offset + l.size) as usize,
        linear,
    })
}

fn result(r: Result<(), Error>) -> HRESULT {
    match r {
        Ok(()) => S_OK,
        Err(Error::Unsupported) => E_NOTIMPL,
        Err(_) => E_INVALIDARG,
    }
}

/// A copy plan that failed, its copy left to the layout's walk (the first 4 are said).
fn planned_failed(e: Error) {
    static SAID: AtomicU32 = AtomicU32::new(0);
    if SAID.fetch_add(1, Ordering::Relaxed) < 4 {
        tracing::info!(?e, "texture computer: a copy plan failed, the layout's walk copies instead (the first 4 are said)");
    }
}

/// `(tiled base, plane, subresource, linear, row pitch, depth pitch)`.
extern "system" fn copy_into(
    this: This,
    tiled: *mut u8,
    plane: u32,
    subresource: u32,
    linear: *const u8,
    row: u32,
    depth: u32,
) -> HRESULT {
    let c = computer(this);
    let Some(a) = copy_args(c, plane, subresource, row, depth) else {
        return E_INVALIDARG;
    };
    if tiled.is_null() || linear.is_null() {
        return E_INVALIDARG;
    }
    let offset = c.texture().planes[plane as usize].offset as usize;
    // SAFETY: the title's memory holds the whole texture and its rows.
    let (tiled, linear) = unsafe {
        (
            std::slice::from_raw_parts_mut(tiled.add(offset), a.tiled - offset),
            std::slice::from_raw_parts(linear, a.linear),
        )
    };
    let r = if let Some(shared) = c.shared() {
        let plan = shared.planes[plane as usize].mips[a.mip as usize]
            .get_or_init(|| MipCopyPlan::build(a.layout, a.mip));
        // A plan that cannot place a row (a thick 3D layout's last rows,
        // `Err(TooSmall)`) leaves the copy to the layout's own walk.
        plan.execute::<false>(
            a.layout,
            linear,
            tiled,
            a.mip,
            a.slice,
            row as usize,
            depth as usize,
        )
        .or_else(|e| {
            planned_failed(e);
            a.layout.tile(tiled, a.mip, a.slice, linear, row as usize, depth as usize)
        })
    } else {
        a.layout
            .tile(tiled, a.mip, a.slice, linear, row as usize, depth as usize)
    };
    if r.is_err()
        && let Some(suppressed) = allow_warn()
    {
        if suppressed > 0 {
            tracing::warn!(
                ?r,
                desc = ?c.desc,
                subresource,
                suppressed,
                "texture computer: copy into a texture failed"
            );
        } else {
            tracing::warn!(
                ?r,
                desc = ?c.desc,
                subresource,
                row,
                depth,
                linear_len = a.linear,
                tiled_len = a.tiled - offset,
                layout_size = a.layout.size,
                need_tiled = a.layout.bytes_from(a.mip),
                planned = c.shared().is_some(),
                "texture computer: copy into a texture failed"
            );
        }
    }
    result(r)
}

/// `(linear, plane, subresource, sample, tiled base, row pitch, depth
/// pitch)`.
#[allow(clippy::too_many_arguments)]
extern "system" fn copy_from(
    this: This,
    linear: *mut u8,
    plane: u32,
    subresource: u32,
    _sample: u32,
    tiled: *const u8,
    row: u32,
    depth: u32,
) -> HRESULT {
    let c = computer(this);
    let Some(a) = copy_args(c, plane, subresource, row, depth) else {
        return E_INVALIDARG;
    };
    if tiled.is_null() || linear.is_null() {
        return E_INVALIDARG;
    }
    let offset = c.texture().planes[plane as usize].offset as usize;
    // SAFETY: the title's memory holds the whole texture and its rows.
    let (tiled, linear) = unsafe {
        (
            std::slice::from_raw_parts(tiled.add(offset), a.tiled - offset),
            std::slice::from_raw_parts_mut(linear, a.linear),
        )
    };
    let r = if let Some(shared) = c.shared() {
        let plan = shared.planes[plane as usize].mips[a.mip as usize]
            .get_or_init(|| MipCopyPlan::build(a.layout, a.mip));
        plan.execute::<true>(
            a.layout,
            tiled,
            linear,
            a.mip,
            a.slice,
            row as usize,
            depth as usize,
        )
        .or_else(|e| {
            planned_failed(e);
            a.layout.detile(tiled, a.mip, a.slice, linear, row as usize, depth as usize)
        })
    } else {
        a.layout
            .detile(tiled, a.mip, a.slice, linear, row as usize, depth as usize)
    };
    if r.is_err()
        && let Some(suppressed) = allow_warn()
    {
        if suppressed > 0 {
            tracing::warn!(
                ?r,
                desc = ?c.desc,
                subresource,
                suppressed,
                "texture computer: copy out of a texture failed"
            );
        } else {
            tracing::warn!(?r, desc = ?c.desc, subresource, "texture computer: copy out of a texture failed");
        }
    }
    result(r)
}

#[repr(C)]
pub struct PackedMips {
    pub standard: u8,
    pub packed: u8,
    pub tiles: u32,
    pub start: u32,
}

#[repr(C)]
pub struct SubresourceTiling {
    pub width: u32,
    pub height: u16,
    pub depth: u16,
    pub start: u32,
}

const TILE: u64 = 64 << 10;

/// `(total tiles, packed mips, tile shape in texels, in: room / out:
/// count, first, subresource tilings)`, in 64 KiB tiles of plane 0, for 2D
/// 64 KiB modes only (others fail, as on the console). The mip tail is the
/// packed part, tile 0 of each slice; tilings list the standard mips of
/// every slice in turn. With a tail the console's library lists two slices
/// at most and zeroes all but the first; so do we (the title reads slice 0
/// only).
extern "system" fn tiling(
    this: This,
    tiles: *mut u32,
    packed: *mut PackedMips,
    shape: *mut [u32; 3],
    count: *mut u32,
    first: u32,
    out: *mut SubresourceTiling,
) -> HRESULT {
    let c = computer(this);
    let l = &c.texture().planes[0].layout;
    if l.alignment != TILE {
        return E_FAIL;
    }
    if l.thick {
        return E_NOTIMPL;
    }
    let standard = l.first_tail_mip;
    let tail = standard < c.mips;
    let tail_tiles = match standard {
        0 => l.slice_size / TILE,
        s if s < c.mips => l.mips[s as usize - 1].offset / TILE,
        _ => 0,
    };
    let block = l.desc.block;
    // SAFETY: each output is null or room for its value; `out` has room
    // for `*count` entries.
    unsafe {
        if let Some(t) = tiles.as_mut() {
            *t = (l.size / TILE) as u32;
        }
        if let Some(p) = packed.as_mut() {
            *p = PackedMips {
                standard: standard as u8,
                packed: (c.mips - standard) as u8,
                tiles: tail_tiles as u32,
                start: 0,
            };
        }
        if let Some(s) = shape.as_mut() {
            *s = [l.block[0] * block, l.block[1] * block, l.block[2]];
        }
        if let Some(n) = count.as_mut() {
            let slices = if tail { l.slices.min(2) } else { l.slices };
            let wanted = (standard * slices).saturating_sub(first).min(*n);
            for i in 0..wanted {
                let (slice, mip) = ((first + i) / standard, (first + i) % standard);
                let m = &l.mips[mip as usize];
                let entry = if tail && slice > 0 {
                    SubresourceTiling {
                        width: 0,
                        height: 0,
                        depth: 0,
                        start: 0,
                    }
                } else {
                    SubresourceTiling {
                        width: m.pitch / l.block[0],
                        height: (m.rows / l.block[1]) as u16,
                        depth: 1,
                        start: ((u64::from(slice) * l.slice_size + m.offset) / TILE) as u32,
                    }
                };
                out.add(i as usize).write(entry);
            }
            *n = wanted;
        }
    }
    S_OK
}

/// Slot 0x30 `(plane, mip, x, y, z or slice, sample, bit position)`: an
/// element's byte offset from the texture's start. The title reads
/// texels of a 128x4 `4KB_S` texture on the CPU through it (title+0x5151c90);
/// an error returned as an offset made it read wild memory. 0 if outside.
extern "system" fn element_offset(
    this: This,
    plane: u32,
    mip: u32,
    x: u64,
    y: u32,
    z: u32,
    _sample: u32,
    bit: *mut u32,
) -> u64 {
    if !bit.is_null() {
        // SAFETY: the caller passes room for the bit position or null.
        unsafe { bit.write(0) };
    }
    let Some(p) = computer(this).texture().planes.get(plane as usize) else {
        return 0;
    };
    let x = u32::try_from(x).unwrap_or(u32::MAX);
    match p.layout.offset(mip, x, y, z) {
        Ok(at) => p.offset + at,
        Err(e) => {
            tracing::warn!(?e, mip, x, y, z, "texture computer: texel outside its texture");
            0
        }
    }
}

/// Slots the title does not call: size, alignment, offsets, coordinates,
/// view descriptor, tiled-resource query.
extern "system" fn unused(this: This) -> HRESULT {
    tracing::warn!(desc = ?computer(this).desc, "texture computer: method not implemented");
    E_NOTIMPL
}

#[repr(C)]
struct Vtable([*const (); 13]);
// SAFETY: function addresses only.
unsafe impl Sync for Vtable {}

static VTABLE: Vtable = Vtable([
    add_ref as *const (),   // 0x00
    release as *const (),   // 0x08
    layout as *const (),    // 0x10
    unused as *const (),    // 0x18 size
    unused as *const (),    // 0x20 alignment
    unused as *const (),    // 0x28 mip offset
    element_offset as *const (), // 0x30
    unused as *const (),    // 0x38 element coordinate
    copy_into as *const (), // 0x40
    copy_from as *const (), // 0x48
    tiling as *const (),    // 0x50
    unused as *const (),    // 0x58 view descriptor
    unused as *const (),    // 0x60 tiled resource?
]);

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "xg",
        dlls: &["xg_xs.dll"],
        exports: vec![
            hle_export!(XGCreateTextureComputer),
            hle_export!(XGSuggestSwizzleMode),
        ],
    }
}

