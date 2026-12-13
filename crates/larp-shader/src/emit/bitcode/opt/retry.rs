//! Some mesh programs still peel lanes by an unrelated descriptor key
//! around a read-only SampleLevel. Its handles and coordinates are already
//! independent of the elected key. Keep that sample once per lane.

use super::{Bin, Cast, Module, Op, Term, V, for_each_operand, map_operands, pred};

impl Module {
    fn retry_op(&self, v: V) -> Option<&Op> {
        let V::Inst(id) = v else { return None };
        Some(&self.insts[id as usize].op)
    }

    fn retry_pair(&self, packed: V) -> Option<[V; 2]> {
        let Op::Bin(Bin::Or, lo, top) = *self.retry_op(packed)? else { return None };
        let Op::Bin(Bin::Shl, hi, amount) = *self.retry_op(top)? else { return None };
        let Op::Cast(Cast::ZExt, x) = *self.retry_op(lo)? else { return None };
        let Op::Cast(Cast::ZExt, y) = *self.retry_op(hi)? else { return None };
        (self.int_k(amount) == Some((64, 32))).then_some([x, y])
    }

    // The first active lane matches both of its own pairs on every pass.
    fn retry_match(&self, test: V, block: usize) -> bool {
        let Some(Op::Cmp(pred::EQ, a, b)) = self.retry_op(test) else { return false };
        let (Some(first), Some(own)) = (self.retry_pair(*a), self.retry_pair(*b)) else { return false };
        first.into_iter().zip(own).all(|(v, key)| {
            let V::Inst(id) = v else { return false };
            let Some(Op::Call(f, args)) = self.retry_op(v) else { return false };
            self.blocks[block].body.contains(&id)
                && self.funcs[*f as usize].name == "dx.op.waveReadLaneFirst.i32"
                && matches!(args.as_slice(), &[op, src] if self.int_k(op) == Some((32, 118)) && src == key)
        })
    }

    fn sample_retry(&self, b: usize, escapes: &[bool], varying: &mut [bool]) -> Option<(usize, Vec<(u32, V)>)> {
        let block = &self.blocks[b];
        let Term::CondBr(c, again, exit) = block.term? else { return None };
        if again != b || exit == b {
            return None;
        }
        let Op::Bin(Bin::And, retry, guard) = *self.retry_op(c)? else { return None };
        let Op::Select(hi, neg, yes) = *self.retry_op(retry)? else { return None };
        let Op::Bin(Bin::Xor, lo, flip) = *self.retry_op(neg)? else { return None };
        let Op::Cmp(pred::IULT, next, limit) = *self.retry_op(guard)? else { return None };
        let Op::Bin(Bin::Add, V::Inst(counter), one) = *self.retry_op(next)? else { return None };
        // No helper lanes in a mesh shader. At most 32 passes can be
        // needed, regardless of per-lane keys, before this counter expires.
        if self.int_k(yes) != Some((1, 1))
            || self.int_k(flip) != Some((1, 1))
            || self.int_k(one) != Some((32, 1))
            || self.int_k(limit) != Some((32, 256))
            || !self.retry_match(hi, b)
            || !self.retry_match(lo, b)
            || !block.phis.contains(&counter)
        {
            return None;
        }

        // Track dependence on the retry number or which lanes remain.
        // No such value may escape except a selected sample component
        // which is committed on exactly the iteration its lane exits.
        for &id in &block.phis {
            if escapes[id as usize] {
                return None;
            }
            varying[id as usize] = true;
        }
        let mut sample = None;
        for &id in &block.body {
            let op = &self.insts[id as usize].op;
            let mut varies = false;
            for_each_operand(op, |v| {
                if let V::Inst(i) = v {
                    varies |= varying[i as usize];
                }
            });
            match op {
                Op::Call(f, _) => match self.funcs[*f as usize].name.as_str() {
                    "dx.op.waveReadLaneFirst.i32" if !varies => varies = true,
                    "dx.op.sampleLevel.f32" if !varies && sample.is_none() => sample = Some(V::Inst(id)),
                    "dx.op.rawBufferLoad.f32"
                    | "dx.op.binary.i32"
                    | "dx.op.createHandleFromHeap"
                    | "dx.op.annotateHandle"
                        if !varies => {}
                    _ => return None,
                },
                Op::Bin(..) | Op::Cmp(..) | Op::Cast(..) | Op::Select(..) | Op::Extract(..) => {}
                _ => return None,
            }
            varying[id as usize] = varies;
        }
        let sample = sample?;
        let mut results = Vec::new();
        for &phi in &block.phis {
            let Op::Phi(inc) = self.retry_op(V::Inst(phi))? else { return None };
            if inc.len() != 2 {
                return None;
            }
            let &(back, _) = inc.iter().find(|v| v.1 == b)?;
            let &(initial, _) = inc.iter().find(|v| v.1 != b)?;
            if phi == counter {
                if back != next || self.int_k(initial) != Some((32, 0)) {
                    return None;
                }
                continue;
            }
            let V::Inst(id) = back else { return None };
            let Op::Select(cond, value, old) = *self.retry_op(back)? else { return None };
            let Op::Bin(Bin::And, a, d) = *self.retry_op(cond)? else { return None };
            let Op::Cast(Cast::Bitcast, component) = *self.retry_op(value)? else { return None };
            let Op::Extract(read, _) = *self.retry_op(component)? else { return None };
            if old != V::Inst(phi) || (a, d) != (hi, lo) || read != sample {
                return None;
            }
            results.push((id, value));
        }
        if results.is_empty()
            || block.body.iter().any(|&id| {
                escapes[id as usize] && varying[id as usize] && !results.iter().any(|&(out, _)| out == id)
            })
        {
            return None;
        }
        Some((exit, results))
    }

    pub(super) fn fold_sample_retries(&mut self) -> bool {
        if self.stores_to_buffers()
            || self
                .funcs
                .iter()
                .any(|f| f.name.starts_with("dx.op.textureStore") || f.name.starts_with("dx.op.barrier"))
        {
            return false;
        }
        let mut owner = vec![usize::MAX; self.insts.len()];
        let mut escapes = vec![false; self.insts.len()];
        for (i, block) in self.blocks.iter().enumerate() {
            for &id in block.phis.iter().chain(&block.body) {
                owner[id as usize] = i;
            }
        }
        for (i, block) in self.blocks.iter().enumerate() {
            let mut used = |v| {
                if let V::Inst(id) = v
                    && owner[id as usize] != i
                {
                    escapes[id as usize] = true;
                }
            };
            for &id in block.phis.iter().chain(&block.body) {
                for_each_operand(&self.insts[id as usize].op, &mut used);
            }
            if let Some(Term::CondBr(cond, ..)) = block.term {
                used(cond);
            }
        }

        let mut varying = vec![false; self.insts.len()];
        let mut replace = vec![None; self.insts.len()];
        let mut changed = false;
        for b in 0..self.blocks.len() {
            if let Some((exit, values)) = self.sample_retry(b, &escapes, &mut varying) {
                self.blocks[b].term = Some(Term::Br(exit));
                for (id, value) in values {
                    replace[id as usize] = Some(value);
                }
                changed = true;
            }
            for &id in self.blocks[b].phis.iter().chain(&self.blocks[b].body) {
                varying[id as usize] = false;
            }
        }
        if changed {
            for inst in &mut self.insts {
                map_operands(&mut inst.op, |v| match v {
                    V::Inst(i) => replace[i as usize].unwrap_or(v),
                    _ => v,
                });
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_lane_match_uses_both_elected_words_and_the_local_lane() {
        let mut m = Module::default();
        let entry = m.new_block();
        let body = m.new_block();
        let t = m.int(32);
        let wide = m.int(64);
        let fty = m.func_ty(t, vec![t, t]);
        let f = m.function("dx.op.waveReadLaneFirst.i32", fty, None, false);
        let op = m.i32(118);
        let a = m.phi(entry, t);
        let b = m.phi(entry, t);
        let x = m.call(body, f, vec![op, a]);
        let y = m.call(body, f, vec![op, b]);
        let pack = |m: &mut Module, lo, hi, amount| {
            let n = m.int_const(wide, amount);
            let lower = m.cast(body, Cast::ZExt, lo, wide);
            let upper = m.cast(body, Cast::ZExt, hi, wide);
            let upper = m.bin(body, Bin::Shl, upper, n);
            m.bin(body, Bin::Or, lower, upper)
        };
        let first = pack(&mut m, x, y, 32);
        let own = pack(&mut m, a, b, 32);
        let cond = m.cmp(body, pred::EQ, first, own);
        assert!(m.retry_match(cond, body));
        assert!(!m.retry_match(cond, entry));
        for (lo, hi, bits) in [(b, a, 32), (a, a, 32), (a, b, 31)] {
            let other = pack(&mut m, lo, hi, bits);
            let cond = m.cmp(body, pred::EQ, first, other);
            assert!(!m.retry_match(cond, body));
        }
        let inverted = m.cmp(body, pred::NE, first, own);
        assert!(!m.retry_match(inverted, body));
    }
}
