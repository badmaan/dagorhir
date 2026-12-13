//! Speculate on a descriptor's *source* only. No title memory, GPU-visible
//! slot, holding decision or resource creation on the worker. A late guess
//! is discarded rather than delaying the thread submitting the frame.

mod owned;
pub(crate) use owned::Views;

use super::{host, streamed_srv_desc};
use crate::texevents::Hosted;
use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc};
use windows::Win32::Graphics::Direct3D12::*;

const KIND: D3D12_DESCRIPTOR_HEAP_TYPE = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
const N: usize = 8192;
const BLOCK: usize = 16;
type Records = [[u32; 2]; BLOCK];

struct Source {
    texture: Weak<Hosted>,
    view: [u32; 10],
}

impl Source {
    fn matches(&self, hosted: &Arc<Hosted>, words: &[u32; 10]) -> bool {
        // The weak reference prevents address reuse. Hosted owns a single
        // immutable native allocation (or an immutable subview of its owner).
        self.texture.as_ptr() == Arc::as_ptr(hosted) && self.view == *words
    }
}

struct Pool {
    _heap: ID3D12DescriptorHeap,
    start: usize,
    step: usize,
    entries: Box<[Mutex<Option<Source>>]>,
    free: Box<[std::sync::atomic::AtomicU64]>,
    send: Option<mpsc::SyncSender<Records>>,
}
static POOL: OnceLock<Option<Pool>> = OnceLock::new();

impl Pool {
    fn at(&self, i: usize) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: self.start + i * self.step,
        }
    }

    fn create() -> Option<Self> {
        let ahead = std::env::var_os("LARP_PREPARE_STREAMED_SRVS").is_some_and(|v| v == "1");
        let owned = std::env::var_os("LARP_OWNED_STREAMED_SRVS").is_some_and(|v| v == "1");
        if cfg!(feature = "diagnostics") || !(ahead || owned) {
            return None;
        }
        let device = &host()?.device;
        // SAFETY: a CPU-only heap retained for the lifetime of this device.
        let heap: ID3D12DescriptorHeap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: KIND,
                NumDescriptors: if owned { owned::CAPACITY } else { N } as u32,
                ..Default::default()
            })
        }
        .ok()?;
        // SAFETY: this is the start and matching stride of the heap above.
        let (start, step) = unsafe {
            (
                heap.GetCPUDescriptorHandleForHeapStart().ptr,
                device.GetDescriptorHandleIncrementSize(KIND) as usize,
            )
        };
        let send = if ahead {
            let (send, rx) = mpsc::sync_channel(128);
            std::thread::Builder::new()
                .name("larp-prepare-views".into())
                .spawn(move || {
                    for records in rx {
                        if let Some(Some(pool)) = POOL.get() {
                            pool.fill(device, records);
                        }
                    }
                })
                .ok()?;
            Some(send)
        } else {
            None
        };
        let entries = if owned { 0 } else { N };
        let words = if owned { owned::CAPACITY / 64 } else { 0 };
        Some(Self {
            _heap: heap,
            start,
            step,
            entries: (0..entries).map(|_| Mutex::new(None)).collect(),
            free: (0..words).map(|_| std::sync::atomic::AtomicU64::new(u64::MAX)).collect(),
            send,
        })
    }

    fn fill(&self, device: &ID3D12Device, records: Records) {
        let mut made = 0;
        let _zone = larp_tracy::zone!("views: prepare streamed descriptors");
        // Resolve only permanent, inline shape keys. All addresses name
        // registry entries, never process memory to dereference.
        let views = records.map(|[i, g]| super::super::placed_of(i, g));
        let guesses = crate::texevents::preview(&views);
        for (hosted, words) in guesses.into_iter().flatten() {
            let Some(texture) = hosted.made() else { continue };
            if !self.free.is_empty() {
                made += usize::from(matches!(self.source(device, &hosted, texture, &words), Some((_, true))));
                continue;
            }
            let i = index(&hosted, &words);
            let Ok(mut slot) = self.entries[i].try_lock() else {
                continue;
            };
            if slot.as_ref().is_some_and(|old| old.matches(&hosted, &words)) {
                continue;
            }
            let Some(desc) = streamed_srv_desc(&hosted, texture, &words) else {
                continue;
            };
            // SAFETY: the strong reference keeps the resource live, and
            // this lock excludes all readers of the CPU source descriptor.
            unsafe { device.CreateShaderResourceView(texture, Some(&desc), self.at(i)) };
            *slot = Some(Source {
                texture: Arc::downgrade(&hosted),
                view: words,
            });
            made += 1;
        }
        _zone.text(format_args!("made={made}"));
    }
}

fn index(hosted: &Arc<Hosted>, words: &[u32; 10]) -> usize {
    let addr = Arc::as_ptr(hosted) as usize;
    ((addr >> 4) ^ (addr >> 17) ^ words[4] as usize ^ words[5] as usize) & (N - 1)
}

pub(crate) fn prewarm() {
    let _ = POOL.get_or_init(Pool::create);
}

pub(crate) fn offer(i: u32, g: u32) {
    let Some(Some(pool)) = POOL.get() else { return };
    let Some(send) = &pool.send else { return };
    if !matches!(g >> super::super::KIND_SHIFT, super::super::MIP | super::super::PLACED) {
        return;
    }
    thread_local! {
        static PENDING: std::cell::Cell<(usize, Records)> = const { std::cell::Cell::new((0, [[0; 2]; BLOCK])) };
    }
    let _ = PENDING.try_with(|cell| {
        let (n, mut records) = cell.get();
        records[n] = [i, g];
        if n + 1 == BLOCK {
            let _ = send.try_send(records);
            cell.set((0, records));
        } else {
            cell.set((n + 1, records));
        }
    });
}

pub(super) fn write(
    device: &ID3D12Device,
    hosted: &Arc<Hosted>,
    words: &[u32; 10],
    dest: D3D12_CPU_DESCRIPTOR_HANDLE,
) -> bool {
    let Some(Some(pool)) = POOL.get() else { return false };
    if !pool.free.is_empty() {
        return pool.write_owned(device, hosted, words, dest);
    }
    let i = index(hosted, words);
    let Ok(slot) = pool.entries[i].try_lock() else {
        return false;
    };
    if !slot.as_ref().is_some_and(|old| old.matches(hosted, words)) {
        return false;
    }
    if larp_tracy::connected() {
        // A single trace marker per 256 verified copies on this thread.
        thread_local! {
            static COPIES: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
        }
        let _ = COPIES.try_with(|n| {
            n.set(n.get().wrapping_add(1));
            if n.get() == 0 {
                let _zone = larp_tracy::zone!("views: 256 prepared descriptors used");
            }
        });
    }
    // SAFETY: CopyDescriptorsSimple completes on the CPU under the same
    // lock as the writer. The caller holds the live texture and dest slot.
    unsafe { device.CopyDescriptorsSimple(1, dest, pool.at(i), KIND) };
    true
}
