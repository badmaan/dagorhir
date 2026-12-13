//! Reduce a single submission cut to the visible slices of its staging
//! copies. No CPU reads of the live heap, and no extra bytes between writes.
use super::Queued;
use std::collections::BinaryHeap;

pub(super) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_HEAP_FINAL_WRITES").is_some_and(|v| v == "1"))
}

pub(super) fn resolve(mut input: Vec<Queued>) -> Vec<Queued> {
    if input.iter().any(|q| {
        q.len == 0 || q.at.checked_add(q.len).is_none() || q.offset.checked_add(q.len).is_none()
    }) {
        return input;
    }
    let mut out = Vec::with_capacity(input.len());
    // Each write's sequence number is assigned once while taking its bytes.
    // Index the sorted storage so the heap never has to move COM handles.
    input.sort_unstable_by_key(|q| q.at);
    let mut active = BinaryHeap::new();
    let mut overlapping = Vec::new();
    let mut writes = input.into_iter().peekable();
    while let Some(first) = writes.next() {
        let mut limit = first.at + first.len;
        if writes.peek().is_none_or(|q| q.at >= limit) {
            out.push(first);
            continue;
        }
        overlapping.push(first);
        while let Some(q) = writes.next_if(|q| q.at < limit) {
            limit = limit.max(q.at + q.len);
            overlapping.push(q);
        }
        let stop = overlapping.len();
        let mut cursor = overlapping[0].at;
        let mut next = 0;
        while cursor < limit {
            while next < stop && overlapping[next].at <= cursor {
                active.push((overlapping[next].seq, next));
                next += 1;
            }
            // Discard covered writes lazily. A component has no holes.
            let i = loop {
                let &(_, i) = active.peek().unwrap();
                if overlapping[i].at + overlapping[i].len > cursor {
                    break i;
                }
                active.pop();
            };
            let q = &overlapping[i];
            let mut end = q.at + q.len;
            // Lower priority writes that begin under the winner cannot
            // split it. Keep them active for the uncovered suffix.
            while next < stop && overlapping[next].at < end {
                if overlapping[next].seq > q.seq {
                    end = overlapping[next].at;
                    break;
                }
                active.push((overlapping[next].seq, next));
                next += 1;
            }
            out.push(Queued {
                buffer: q.buffer.clone(),
                arena: q.arena,
                offset: q.offset + (cursor - q.at),
                at: cursor,
                len: end - cursor,
                seq: q.seq,
            });
            cursor = end;
        }
        active.clear();
        overlapping.clear();
    }
    out
}

/// Lane pieces arrive grouped by staging buffer. Sort compact destination
/// keys to identify connected components, retaining source locality in the
/// input. Return true only for a disjoint stream. False restores chronology
/// for the existing ordered recorder.
pub(crate) fn packed(input: &mut Vec<Queued>) -> bool {
    let mut keys = Vec::with_capacity(input.len());
    for (i, q) in input.iter().enumerate() {
        if q.len == 0 || i > u32::MAX as usize || q.at > u32::MAX as u64
            || q.at.checked_add(q.len).is_none() || q.offset.checked_add(q.len).is_none()
        {
            // The normal command planner requires chronology on fallback.
            input.sort_by_key(|q| q.seq);
            return false;
        }
        keys.push(q.at << 32 | i as u64);
    }
    keys.sort_unstable();
    let index = |key: u64| key as u32 as usize;
    let mut complex = Vec::new();
    let mut start = 0;
    while start < keys.len() {
        let mut winner = index(keys[start]);
        let mut end = input[winner].at + input[winner].len;
        let mut next = start + 1;
        while next < keys.len() && keys[next] >> 32 < end {
            let i = index(keys[next]);
            end = end.max(input[i].at + input[i].len);
            if input[i].seq > input[winner].seq {
                winner = i;
            }
            next += 1;
        }
        if next != start + 1 {
            let last = &input[winner];
            // Only remove an entire component when its latest write
            // covers every byte. Resolve all partials with the exact sweep.
            let covers = last.at == keys[start] >> 32 && last.at + last.len == end;
            for &key in &keys[start..next] {
                let i = index(key);
                if covers {
                    if i != winner {
                        input[i].len = 0;
                    }
                } else {
                    if complex.is_empty() {
                        complex.resize(input.len(), false);
                    }
                    complex[i] = true;
                }
            }
        }
        start = next;
    }
    if complex.is_empty() {
        input.retain(|q| q.len != 0);
        return true;
    }
    let mut rest = Vec::new();
    let mut kept = Vec::with_capacity(input.len());
    for (q, split) in input.drain(..).zip(complex) {
        if split {
            rest.push(q);
        } else if q.len != 0 {
            kept.push(q);
        }
    }
    kept.extend(resolve(rest));
    *input = kept;
    true
}
