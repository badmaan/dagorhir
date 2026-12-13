//! Merge adjacent dwords read from one raw record, after lowering and
//! simplification expose the loop bound and the surviving components.
//! Keep reads inside the same basic block. Widening never fetches a
//! component absent from the original program.

use super::{Bin, Module, Op, Term, V, for_each_operand, pred};
use crate::emit::shader::{CONSTANTS_REACH, RAW_ACCESS_LIMIT};

impl Module {
    fn record_op(&self, v: V) -> Option<&Op> {
        let V::Inst(id) = v else { return None };
        Some(&self.insts[id as usize].op)
    }

    /// The hardware loop guard uses a separate counter. Both phis start
    /// at zero on the same edge and increment by one on the same edge.
    /// The back edge is taken only when the next counter is below 256.
    fn record_counter(&self, header: usize, index: V) -> bool {
        let recurrence = |value: V| {
            let V::Inst(id) = value else { return None };
            if !self.blocks[header].phis.contains(&id) {
                return None;
            }
            let Op::Phi(inc) = self.record_op(value)? else {
                return None;
            };
            if inc.len() != 2 {
                return None;
            }
            let &(_, entry) = inc.iter().find(|p| self.int_k(p.0) == Some((32, 0)))?;
            let &(next, back) = inc.iter().find(|p| p.1 != entry)?;
            let Op::Bin(Bin::Add, old, one) = self.record_op(next)? else {
                return None;
            };
            (*old == value && self.int_k(*one) == Some((32, 1))).then_some((entry, back, next))
        };
        let Some((entry, latch, _)) = recurrence(index) else {
            return false;
        };
        let mut b = latch;
        // The translator can keep an empty block on the back edge.
        if matches!(self.term(b), Some(Term::Br(h)) if h == header) {
            let mut preds = self
                .blocks
                .iter()
                .enumerate()
                .filter(|(_, block)| super::successors(block.term).contains(&latch));
            let Some((source, _)) = preds.next() else { return false };
            if preds.next().is_some() {
                return false;
            }
            b = source;
        }
        let Some(Term::CondBr(cond, exit, again)) = self.term(b) else {
            return false;
        };
        let target = if b == latch { header } else { latch };
        if exit == again || again != target {
            return false;
        }
        let Some(Op::Bin(Bin::Or, left, right)) = self.record_op(cond) else {
            return false;
        };
        [*left, *right].into_iter().any(|test| {
            let Some(Op::Cmp(pred::IUGE, next, limit)) = self.record_op(test) else {
                return false;
            };
            let Some(Op::Bin(Bin::Add, counter, _)) = self.record_op(*next) else {
                return false;
            };
            self.int_k(*limit) == Some((32, 256))
                && recurrence(*counter)
                    .is_some_and(|(initial, back, inc)| initial == entry && back == latch && inc == *next)
        })
    }

    /// Return a common key, relative byte offset and start address.
    /// Mesh records have an unclamped sum. For pixel records the last
    /// return value instead preserves the original guarded address.
    fn record_address(&self, block: usize, id: u32) -> Option<((V, V, Option<V>), u32, V)> {
        let Op::Call(f, args) = self.record_op(V::Inst(id))? else {
            return None;
        };
        let &[opcode, handle, address, _, mask, alignment] = args.as_slice() else {
            return None;
        };
        if self.funcs[*f as usize].name != "dx.op.rawBufferLoad.f32"
            || self.int_k(opcode) != Some((32, 139))
            || self.int_k(mask) != Some((8, 1))
            || self.int_k(alignment) != Some((32, 4))
        {
            return None;
        }
        let Op::Call(clamp, args) = self.record_op(address)? else {
            return None;
        };
        let &[op, guarded, limit] = args.as_slice() else {
            return None;
        };
        if self.funcs[*clamp as usize].name != "dx.op.binary.i32"
            || self.int_k(op) != Some((32, 40))
            || self.int_value(limit) != Some(i64::from(RAW_ACCESS_LIMIT))
        {
            return None;
        }
        let Op::Select(test, offset, sum) = *self.record_op(guarded)? else {
            return None;
        };
        let Op::Bin(Bin::Add, raw, bias) = *self.record_op(sum)? else {
            return None;
        };
        if raw != offset || !matches!(self.record_op(test), Some(Op::Cmp(pred::IULT, a, b)) if *a == sum && *b == bias)
        {
            return None;
        }
        let mut base = offset;
        let mut byte = 0u32;
        while let Some(Op::Bin(Bin::Add, a, b)) = self.record_op(base) {
            let Some((32, k)) = self.int_k(*b) else { break };
            byte = byte.checked_add(k as u32)?;
            base = *a;
        }
        if crate::emit::by_hash::pixel_records(crate::emit::by_hash::current_hash()) {
            // A fixed table word names either (1) a view starting <=12
            // bytes before its data, or (2) a heap view whose end lies
            // strictly below RAW_ACCESS_LIMIT. Restrict (1) to addresses
            // that cannot clamp. For (2), keep the first UMin. Subsequent
            // dwords beyond the clamp are still outside the view, so each
            // reads zero, just as its own clamped scalar read would.
            const { assert!(CONSTANTS_REACH < RAW_ACCESS_LIMIT as u64) }
            let V::Inst(shift) = bias else { return None };
            if !self.table_shifts.contains(&shift) { return None; }
            let (key, max) = if let Some((32, k)) = self.int_k(base) {
                byte = byte.checked_add(k as u32)?;
                (None, 0u64)
            } else {
                let Op::Bin(Bin::Mul, index, stride) = *self.record_op(base)? else { return None };
                let (32, step) = self.int_k(stride)? else { return None };
                if step == 0 || step % 4 != 0 { return None; }
                (Some(base), u64::from(self.byte_upper(index, 10)) * step)
            };
            let last = max.checked_add(u64::from(byte))?;
            if !byte.is_multiple_of(4) || last > u64::from(RAW_ACCESS_LIMIT - 12)
                || last > u64::from(u32::MAX) - CONSTANTS_REACH
            {
                return None;
            }
            return Some(((handle, bias, key), byte, address));
        }
        let (key, max) = if let Some((32, k)) = self.int_k(base) {
            byte = byte.checked_add(k as u32)?;
            (None, 0)
        } else {
            let Op::Bin(Bin::Mul, index, stride) = *self.record_op(base)? else {
                return None;
            };
            let (32, step) = self.int_k(stride)? else { return None };
            match (step, self.record_op(index)) {
                (80, Some(Op::Bin(Bin::And, a, b)))
                    if [*a, *b].into_iter().any(|v| self.int_k(v) == Some((32, 255))) => {}
                (60 | 144, _) if self.record_counter(block, index) => {}
                _ => return None,
            }
            (Some(base), 255 * step)
        };
        if !byte.is_multiple_of(4) || max + u64::from(byte) + CONSTANTS_REACH > u64::from(RAW_ACCESS_LIMIT) {
            return None;
        }
        Some(((handle, bias, key), byte, sum))
    }

    pub(super) fn pack_table_records(&mut self) -> bool {
        if self.stores_to_buffers() || self.funcs.iter().any(|f| f.name.starts_with("dx.op.barrier")) {
            return false;
        }
        let mut read = vec![false; self.insts.len()];
        for &id in &self.record_reads {
            read[id as usize] = true;
        }
        // Reject status uses, whole aggregate uses and already widened loads.
        for block in &self.blocks {
            for &id in block.phis.iter().chain(&block.body) {
                let op = &self.insts[id as usize].op;
                if matches!(op, Op::Extract(_, 0)) {
                    continue;
                }
                for_each_operand(op, |v| {
                    if let V::Inst(i) = v {
                        read[i as usize] = false;
                    }
                });
            }
        }
        let mut replace = vec![None; self.insts.len()];
        let mut changed = false;
        let mut words = Vec::new();
        for b in 0..self.blocks.len() {
            words.clear();
            for (pos, &id) in self.blocks[b].body.iter().enumerate() {
                if read[id as usize]
                    && let Some((key, byte, sum)) = self.record_address(b, id)
                {
                    words.push((key, byte, pos, id, sum));
                }
            }
            words.sort_unstable();
            let mut pending = &words[..];
            while let Some(&(key, start, pos, first, address)) = pending.first() {
                let mut count = 1;
                while count < pending.len().min(4) {
                    let (other, byte, at, _, _) = pending[count];
                    if other != key || byte != start + 4 * count as u32 || at < pos {
                        break;
                    }
                    count += 1;
                }
                if count > 1 {
                    let mask = self.i8((1 << count) - 1);
                    let Op::Call(_, args) = &mut self.insts[first as usize].op else {
                        unreachable!()
                    };
                    args[2] = address;
                    args[4] = mask;
                    for (j, &(_, _, _, id, _)) in pending[..count].iter().enumerate().skip(1) {
                        replace[id as usize] = Some((V::Inst(first), j as u32));
                    }
                    changed = true;
                }
                pending = &pending[count..];
            }
        }
        if changed {
            for inst in &mut self.insts {
                if let Op::Extract(V::Inst(i), 0) = inst.op
                    && let Some((first, component)) = replace[i as usize]
                {
                    inst.op = Op::Extract(first, component);
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_index_tracks_the_bounded_loop() {
        let accepts = |split, start, step, max, reversed, operation| {
            let mut m = Module::default();
            let entry = m.new_block();
            let header = m.new_block();
            let latch = if split { m.new_block() } else { header };
            let exit = m.new_block();
            let ty = m.int(32);
            let counter = m.phi(header, ty);
            let index = m.phi(header, ty);
            let (zero, one) = (m.i32(0), m.i32(1));
            let (initial, stride, limit) = (m.i32(start), m.i32(step), m.i32(max));
            let n = m.bin(header, Bin::Add, counter, one);
            let i = m.bin(header, Bin::Add, index, stride);
            m.set_phi(counter, vec![(zero, entry), (n, latch)]);
            m.set_phi(index, vec![(initial, entry), (i, latch)]);
            let guard = m.cmp(header, pred::IUGE, n, limit);
            let other = m.cmp(header, pred::EQ, i, zero);
            let test = m.bin(header, operation, other, guard);
            m.terminate(entry, Term::Br(header));
            let (t, f) = if reversed { (latch, exit) } else { (exit, latch) };
            m.terminate(header, Term::CondBr(test, t, f));
            if split {
                m.terminate(latch, Term::Br(header));
            }
            m.terminate(exit, Term::Ret);
            m.record_counter(header, index)
        };
        for split in [false, true] {
            assert!(accepts(split, 0, 1, 256, false, Bin::Or));
            assert!(!accepts(split, 1, 1, 256, false, Bin::Or));
            assert!(!accepts(split, 0, 2, 256, false, Bin::Or));
            assert!(!accepts(split, 0, 1, 257, false, Bin::Or));
            assert!(!accepts(split, 0, 1, 256, true, Bin::Or));
            assert!(!accepts(split, 0, 1, 256, false, Bin::And));
        }
    }
}
