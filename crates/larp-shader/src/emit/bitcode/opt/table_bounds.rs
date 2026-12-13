//! Fold each guarded table address into one bounded sum. Run after
//! record packing, preserving all surviving reads and their order.

use super::{Bin, Module, Op, V, pred};
use crate::emit::shader::{CONSTANTS_REACH, RAW_ACCESS_LIMIT};

impl Module {
    // All arithmetic is unsigned i32. Saturation is an upper bound even
    // in the presence of modular wrap. Unsupported inputs remain unbounded.
    pub(super) fn byte_upper(&self, v: V, depth: u8) -> u32 {
        if let Some((32, k)) = self.int_k(v) {
            return k as u32;
        }
        let V::Inst(id) = v else { return u32::MAX };
        if depth == 0 {
            return u32::MAX;
        }
        let upper = |v| self.byte_upper(v, depth - 1);
        let inst = &self.insts[id as usize].op;
        if let Op::Bin(op, a, b) = *inst {
            return match op {
                Bin::Add => upper(a).saturating_add(upper(b)),
                Bin::Mul => upper(a).saturating_mul(upper(b)),
                Bin::And => upper(a).min(upper(b)),
                Bin::Shl | Bin::LShr => {
                    let Some((32, k @ 0..32)) = self.int_k(b) else { return u32::MAX };
                    if op == Bin::Shl { upper(a).saturating_mul(1 << k) } else { upper(a) >> k }
                }
                _ => u32::MAX,
            };
        }
        if let Some((_, _, _, cap)) = self.address_min(inst)
            && let Some((32, k)) = self.int_k(cap)
        {
            return k as u32;
        }
        u32::MAX
    }

    fn address_min(&self, inst: &Op) -> Option<(u32, V, V, V)> {
        let Op::Call(g, args) = inst else { return None };
        let &[code, address, cap] = args.as_slice() else { return None };
        (self.funcs[*g as usize].name == "dx.op.binary.i32" && self.int_k(code) == Some((32, 40)))
            .then_some((*g, code, address, cap))
    }

    fn table_sum(&self, address: V) -> Option<(V, V, V, u64)> {
        let op = |v| match v {
            V::Inst(id) => Some(&self.insts[id as usize].op),
            _ => None,
        };
        let Op::Select(test, offset, sum) = *op(address)? else { return None };
        let Op::Bin(Bin::Add, a, shift @ V::Inst(id)) = *op(sum)? else { return None };
        if offset != a
            || !self.table_shifts.contains(&id)
            || !matches!(*op(test)?, Op::Cmp(pred::IULT, x, y) if x == sum && y == shift)
        {
            return None;
        }
        // Lower::view_shift only marks the listed shift of a fixed table
        // entry. The host writes either a 0..12-byte raw_window shift or
        // an offset into HostHeap::heap_view, bounded by CONSTANTS_REACH.
        let last = u64::from(self.byte_upper(offset, 10)) + CONSTANTS_REACH;
        Some((offset, shift, sum, last))
    }

    pub(super) fn fold_table_bounds(&mut self) -> bool {
        const { assert!(CONSTANTS_REACH <= RAW_ACCESS_LIMIT as u64 && RAW_ACCESS_LIMIT < 1 << 31) }
        if self.table_shifts.is_empty() {
            return false;
        }
        let mut changed = false;
        for b in 0..self.blocks.len() {
            let body = std::mem::take(&mut self.blocks[b].body);
            self.blocks[b].body.reserve(body.len());
            let mut caps = Vec::new();
            for id in body {
                if let Some((g, code, address, limit)) = self.address_min(&self.insts[id as usize].op)
                    && self.int_k(limit) == Some((32, u64::from(RAW_ACCESS_LIMIT)))
                    && let Some((offset, shift, sum, last)) = self.table_sum(address)
                {
                    // Let L be the raw cap and S the shift. S <= L and
                    // 2L < 2^32, so overflow implies offset > L. The old
                    // fallback therefore returned L after its UMin. The
                    // same result for every offset is min(offset,L-S)+S.
                    let arg = if last <= u64::from(RAW_ACCESS_LIMIT) {
                        Op::Bin(Bin::Add, offset, shift)
                    } else if last <= u64::from(u32::MAX) {
                        Op::Call(g, vec![code, sum, limit])
                    } else {
                        let cap = match caps.iter().find(|&&(s, _)| s == shift) {
                            Some(&(_, cap)) => cap,
                            None => {
                                let cap = self.bin(b, Bin::Sub, limit, shift);
                                caps.push((shift, cap));
                                cap
                            }
                        };
                        let off = self.call(b, V::Func(g), vec![code, offset, cap]);
                        Op::Bin(Bin::Add, off, shift)
                    };
                    self.insts[id as usize].op = arg;
                    changed = true;
                }
                self.blocks[b].body.push(id);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_sum_respects_both_limits_and_exact_provenance() {
        let mut m = Module::default();
        let b = m.new_block();
        let t = m.int(32);
        let shift = m.phi(b, t);
        let V::Inst(i) = shift else { unreachable!() };
        let offset = m.phi(b, t);
        let sum = m.bin(b, Bin::Add, offset, shift);
        let carry = m.cmp(b, pred::IULT, sum, shift);
        let guarded = m.select(b, carry, offset, sum);
        assert!(m.table_sum(guarded).is_none());
        m.table_shifts.push(i);
        assert_eq!(m.table_sum(guarded).unwrap().3, CONSTANTS_REACH + u64::from(u32::MAX));
        let bad = m.select(b, carry, shift, sum);
        assert!(m.table_sum(bad).is_none());
        let swapped = m.select(b, carry, sum, offset);
        assert!(m.table_sum(swapped).is_none());
        for limit in [RAW_ACCESS_LIMIT, u32::MAX] {
            for max in [limit - CONSTANTS_REACH as u32, limit - CONSTANTS_REACH as u32 + 1] {
                let mask = m.i32(max);
                let off = m.bin(b, Bin::And, offset, mask);
                let sum = m.bin(b, Bin::Add, off, shift);
                let carry = m.cmp(b, pred::IULT, sum, shift);
                let guarded = m.select(b, carry, off, sum);
                assert_eq!(m.table_sum(guarded), Some((off, shift, sum, u64::from(max) + CONSTANTS_REACH)));
                let stride = m.bin(b, Bin::Mul, offset, mask);
                assert_eq!(m.byte_upper(stride, 10), u32::MAX);
            }
        }
    }
}
