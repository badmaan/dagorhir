//! Immutable CPU SRVs belonging to one made allocation. The caller's Arc
//! keeps that allocation and these slots alive across every synchronous
//! copy. GPU-visible destinations keep their own ordinary resource holds.

use super::{Hosted, KIND, POOL, Pool, streamed_srv_desc};
use std::sync::{OnceLock, atomic::{AtomicU64, Ordering}};
use windows::Win32::Graphics::Direct3D12::*;

pub(super) const CAPACITY: usize = 32768;

// A sampled downtown run peaked near 13k live textures. Two sources cover
// a second format or mip view without tying capacity to the title heaps.
#[derive(Default)]
pub(crate) struct Views([OnceLock<Entry>; 2]);

struct Entry {
    words: [u32; 10],
    index: usize,
}

impl Drop for Entry {
    fn drop(&mut self) {
        // Runs at the last owner drop or on losing an initialization race.
        // No reference to the immutable source can survive this allocation.
        if let Some(Some(pool)) = POOL.get() {
            pool.free[self.index / 64].fetch_or(1 << (self.index % 64), Ordering::Release);
        }
    }
}

fn claim(free: &[AtomicU64], seed: usize) -> Option<usize> {
    // Spread creations over the bitmap. Busy words need no retry.
    for i in 0..free.len() {
        let word = (i + seed) % free.len();
        let bits = free[word].load(Ordering::Relaxed);
        if bits != 0 {
            let bit = bits.trailing_zeros() as usize;
            let mask = 1u64 << bit;
            if free[word].fetch_and(!mask, Ordering::Acquire) & mask != 0 {
                return Some(word * 64 + bit);
            }
        }
    }
    None
}

impl Pool {
    /// Return the immutable source and whether this call created it.
    /// Never wait for a different thread's driver call. Race losers
    /// release only their private CPU slot, then check the winning view.
    pub(super) fn source(
        &self,
        device: &ID3D12Device,
        hosted: &Hosted,
        texture: &ID3D12Resource,
        words: &[u32; 10],
    ) -> Option<(usize, bool)> {
        let views = hosted.native_views()?;
        for cell in &views.0 {
            if let Some(old) = cell.get() {
                if old.words == *words {
                    return Some((old.index, false));
                }
                continue;
            }
            let desc = streamed_srv_desc(hosted, texture, words)?;
            let index = claim(&self.free, (views as *const Views as usize) >> 7)?;
            let fresh = Entry { words: *words, index };
            // SAFETY: the claimed CPU slot is private until publication.
            // All readers borrow the same native texture and adjusted view.
            unsafe { device.CreateShaderResourceView(texture, Some(&desc), self.at(index)) };
            if cell.set(fresh).is_ok() {
                return Some((index, true));
            }
            let winner = cell.get()?;
            if winner.words == *words {
                return Some((winner.index, false));
            }
        }
        None
    }

    pub(super) fn write_owned(
        &self,
        device: &ID3D12Device,
        hosted: &Hosted,
        words: &[u32; 10],
        dest: D3D12_CPU_DESCRIPTOR_HANDLE,
    ) -> bool {
        let Some(texture) = hosted.made() else { return false };
        let result = self.source(device, hosted, texture, words);
        if larp_tracy::connected() {
            thread_local! {
                static COUNTS: std::cell::Cell<[u16; 3]> = const { std::cell::Cell::new([0; 3]) };
            }
            let _ = COUNTS.try_with(|c| {
                let mut n = c.get();
                n[match result { Some((_, false)) => 0, Some((_, true)) => 1, None => 2 }] += 1;
                if n[0] + n[1] + n[2] == 256 {
                    let _zone = larp_tracy::zone!("views: 256 owned SRVs", "hits={} made={} bypass={}", n[0], n[1], n[2]);
                    n = [0; 3];
                }
                c.set(n);
            });
        }
        let Some((index, _)) = result else { return false };
        // SAFETY: the allocation's immutable CPU source remains leased
        // through this copy. The caller serializes destination writes.
        unsafe { device.CopyDescriptorsSimple(1, dest, self.at(index), KIND) };
        true
    }
}
