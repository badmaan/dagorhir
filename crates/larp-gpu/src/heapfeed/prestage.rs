//! Small fed-heap snapshots, after Vodka 0.6 / tequila. Keep cached bytes
//! until the same sequence cut as the large writes. Reserve upload space
//! at announcement so a drain never needs a driver allocation or a retry.
use super::*;
use std::collections::VecDeque;

const MAX_WRITE: usize = 4096;
const MAX_BYTES: usize = 1 << 20;
const MAX_ENTRIES: usize = 16_384;
const BLOCK: usize = 16 << 10;

pub(super) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = copy_coalesce_opt_enabled() && std::env::var_os("LARP_HEAP_PRESTAGE").is_some_and(|v| v == "1");
        if on {
            tracing::info!("fed heap: pre-stage small lane writes in cached memory");
        }
        on
    })
}

#[derive(Clone, Copy)]
struct Write {
    at: u64,
    seq: u64,
    offset: u32,
    len: u16,
    source: usize,
}

/// A lane owns its unconsumed suffix. Prefixes passed to a submission are
/// disjoint and the lane's staging arena keeps the entire mapping alive.
struct Room {
    buffer: ID3D12Resource,
    arena: Option<usize>,
    data: usize,
    offset: u64,
    len: usize,
}

impl Room {
    fn advance(&mut self, n: usize) {
        self.data += n;
        self.offset += n as u64;
        self.len -= n;
    }
}

#[derive(Default)]
pub(super) struct Pending {
    writes: Vec<Write>,
    bytes: Vec<u8>,
    rooms: VecDeque<Room>,
    capacity: usize,
}

impl Pending {
    pub(super) fn accepts(&self, len: usize) -> bool {
        len <= MAX_WRITE && self.bytes.len() + len <= MAX_BYTES && self.writes.len() < MAX_ENTRIES
    }

    pub(super) fn snapshot(
        &mut self,
        a: usize,
        b: usize,
        start: usize,
        staging: &mut Staging,
        made: &mut Option<Made>,
    ) -> Result<(), Want> {
        let offset = self.bytes.len();
        let len = b - a;
        // We only join touching or overlapping ranges. A block covers
        // the largest permitted write and no gap space is required.
        if offset + len > self.capacity {
            let Piece { buffer, offset, data, arena } = staging.cut_from(BLOCK as u64, made)?;
            debug_assert!(arena.is_some());
            self.rooms.push_back(Room { buffer, offset, data: data as usize, arena, len: BLOCK });
            self.capacity += BLOCK;
        }
        self.bytes.resize(offset + len, 0);
        let seq = ordered(a, len, || read_cached(a, &mut self.bytes[offset..]));
        self.writes.push(Write { at: (a - start) as u64, seq, offset: offset as u32, len: len as u16, source: 0 });
        Ok(())
    }

    pub(super) fn drain(&mut self, cut: u64, number: u64, staging: &mut Staging, batch: &mut Batch) -> bool {
        let n = self.writes.partition_point(|w| w.seq < cut);
        if n == 0 {
            return !self.writes.is_empty();
        }
        let used = self.writes.get(n).map_or(self.bytes.len(), |w| w.offset as usize);
        let source = batch.sources;
        batch.sources += 1;
        if source == batch.bytes.len() {
            batch.bytes.push(Vec::new());
        }
        let bytes = &mut batch.bytes[source];
        bytes.clear();
        std::mem::swap(bytes, &mut self.bytes);
        self.bytes.extend_from_slice(&bytes[used..]);
        bytes.truncate(used);
        batch.writes.extend(self.writes.drain(..n).map(|w| Write { source, ..w }));
        for w in &mut self.writes {
            w.offset -= used as u32;
        }
        // Hand over the last partial block too when the lane empties. Only
        // a nonempty suffix may keep a staging reservation past this cut.
        let mut need = if self.writes.is_empty() { self.capacity } else { used };
        self.capacity -= need;
        while need != 0 {
            let room = self.rooms.front_mut().expect("reserved before snapshot");
            if need >= room.len {
                need -= room.len;
                let room = self.rooms.pop_front().unwrap();
                staging.taken(room.arena, number);
                batch.rooms.push_back(room);
            } else {
                batch.rooms.push_back(Room {
                    buffer: room.buffer.clone(),
                    offset: room.offset,
                    data: room.data,
                    arena: room.arena,
                    len: need,
                });
                room.advance(need);
                need = 0;
            }
        }
        !self.writes.is_empty()
    }
}

fn read_cached(src: usize, dst: &mut [u8]) {
    if !crate::safecopy::copy_known(src as *const u8, dst.as_mut_ptr(), dst.len()) {
        count(FAULTED, 1);
        if !crate::host::read_title(src as *const u8, dst) {
            dst.fill(0);
        }
    }
}

#[derive(Default)]
pub(super) struct Batch {
    bytes: Vec<Vec<u8>>,
    sources: usize,
    writes: Vec<Write>,
    rooms: VecDeque<Room>,
    scratch: Vec<u8>,
}

fn emit(rooms: &mut VecDeque<Room>, out: &mut Vec<Queued>, mut at: u64, seq: u64, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        let room = rooms.front_mut().expect("cluster fits the reserved prefix");
        let n = bytes.len().min(room.len);
        // SAFETY: this exclusive prefix was cut from the producer's arena.
        // It remains pinned through this submission and is never read by the CPU.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), room.data as *mut u8, n) };
        out.push(Queued {
            at,
            seq,
            buffer: room.buffer.clone(),
            offset: room.offset,
            arena: room.arena,
            len: n as u64,
        });
        room.advance(n);
        if room.len == 0 {
            rooms.pop_front();
        }
        at += n as u64;
        bytes = &bytes[n..];
    }
}

impl Batch {
    fn assemble(&mut self, out: &mut Vec<Queued>, start: usize, own: &[(usize, usize)], plan: &mut CoalesceScratch) {
        let Self { writes, bytes, rooms, scratch, .. } = self;
        let CoalesceScratch { spans, order, clusters, .. } = plan;
        let large = out.len();
        spans.clear();
        spans.extend(out.iter().map(|q| (q.at, q.at + q.len)));
        spans.extend(writes.iter().map(|w| (w.at, w.at + u64::from(w.len))));
        // A mixed cluster cannot be combined without reading WC memory or
        // crossing a large write. Retain its original copies in sequence order.
        // A gap can already contain a later submission's bytes. Never
        // sample live title memory during a drain. The planner splits at
        // the size limit only where spans do not overlap.
        plan_coalesced_clusters_into(spans, start, own, 0, MAX_COALESCE_CLUSTER, order, clusters);
        let payload = |w: Write| {
            let off = w.offset as usize;
            &bytes[w.source][off..off + usize::from(w.len)]
        };
        for &(first, end, lo, hi) in clusters.iter() {
            let group = &mut order[first..end];
            let size = (hi - lo) as usize;
            if group.len() == 1
                || size > MAX_COALESCE_CLUSTER as usize
                || group.iter().any(|&idx| idx < large)
                || overlaps_cards_own(own, start + lo as usize, start + hi as usize)
            {
                for &idx in group.iter().filter(|&&idx| idx >= large) {
                    let w = writes[idx - large];
                    let a = start + w.at as usize;
                    let b = a + usize::from(w.len);
                    let mut from = a;
                    while let Some((x, y)) = next_piece(own, from, b) {
                        emit(rooms, out, (x - start) as u64, w.seq, &payload(w)[x - a..y - a]);
                        from = y;
                    }
                }
                continue;
            }
            scratch.resize(size, 0);
            let overlap = group.windows(2).any(|pair| spans[pair[1]].0 < spans[pair[0]].1);
            if overlap {
                group.sort_unstable_by_key(|&idx| writes[idx - large].seq);
            }
            let mut seq = 0;
            for &idx in group.iter() {
                let w = writes[idx - large];
                seq = seq.max(w.seq);
                let off = (w.at - lo) as usize;
                scratch[off..off + usize::from(w.len)].copy_from_slice(payload(w));
            }
            emit(rooms, out, lo, seq, scratch);
        }
        rooms.clear();
        writes.clear();
        self.sources = 0;
    }
}

thread_local! {
    static BATCH: std::cell::RefCell<Batch> = Default::default();
}

// Recheck previously staged writes too. An ownership change since
// announcement can trim a large write or split it into disjoint pieces.
// A split retains its original upload buffer and submission lifetime.
fn clip_staged(out: &mut Vec<Queued>, start: usize, own: &[(usize, usize)]) {
    let mut i = 0;
    while i < out.len() {
        let q = &out[i];
        let a = start + q.at as usize;
        let b = a + q.len as usize;
        if !overlaps_cards_own(own, a, b) {
            i += 1;
            continue;
        }
        let q = out.swap_remove(i);
        let mut from = a;
        while let Some((x, y)) = next_piece(own, from, b) {
            out.push(Queued {
                at: (x - start) as u64,
                offset: q.offset + (x - a) as u64,
                len: (y - x) as u64,
                seq: q.seq,
                buffer: q.buffer.clone(),
                arena: q.arena,
            });
            from = y;
        }
    }
}

pub(super) fn finish(mut out: Vec<Queued>, number: u64, start: usize, own: &[(usize, usize)]) -> Vec<Queued> {
    BATCH.with_borrow_mut(|batch| {
        drain_lanes(&mut out, number, Some(batch));
        let raw = out.len() + batch.writes.len();
        clip_staged(&mut out, start, own);
        if !batch.writes.is_empty() {
            let _zone =
                larp_tracy::zone!("fed heap: stage cached writes", "captured={} total={raw}", batch.writes.len());
            COALESCE_SCRATCH.with_borrow_mut(|scratch| batch.assemble(&mut out, start, own, scratch));
        }
        out.sort_unstable_by_key(|q| q.seq);
        COALESCE_IN.fetch_add(raw as u64, Ordering::Relaxed);
        COALESCE_OUT.fetch_add(out.len() as u64, Ordering::Relaxed);
    });
    out
}
