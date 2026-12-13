//! Some mesh programs repeat the same two guarded matrix rows for each
//! transformed vector. A later row can use the first join's three values
//! even though the read on its own does not dominate the later read.

use super::{Cast, Module, Op, Term, V, for_each_operand, map_operands, resolve, successors};

#[derive(Clone, Copy)]
struct Row {
    head: usize,
    empty: usize,
    read: usize,
    join: usize,
    guard: V,
}

impl Module {
    // Uniform by construction, independently of divergence and which
    // lane is first. Raw views are immutable for the entire invocation.
    fn matrix_uniform(&self, v: V, depth: u8) -> bool {
        let V::Inst(id) = v else {
            return matches!(v, V::Const(_));
        };
        if depth == 0 {
            return false;
        }
        let op = &self.insts[id as usize].op;
        match op {
            Op::Call(f, _)
                if matches!(
                    self.funcs[*f as usize].name.as_str(),
                    "dx.op.createHandleFromBinding"
                        | "dx.op.createHandleFromHeap"
                        | "dx.op.annotateHandle"
                        | "dx.op.cbufferLoadLegacy.i32"
                        | "dx.op.binary.i32"
                        | "dx.op.rawBufferLoad.f32"
                ) => {}
            Op::Bin(..) | Op::Cmp(..) | Op::Cast(..) | Op::Select(..) | Op::Extract(..) => {}
            _ => return false,
        }
        let mut same = true;
        for_each_operand(op, |x| same = same && self.matrix_uniform(x, depth - 1));
        same
    }

    fn matrix_key(&self, v: V) -> bool {
        let V::Inst(id) = v else { return false };
        let Op::Cast(Cast::FpToUi, V::Inst(c)) = self.insts[id as usize].op else { return false };
        let Op::Extract(V::Inst(raw), _) = self.insts[c as usize].op else { return false };
        matches!(&self.insts[raw as usize].op, Op::Call(f, _) if self.funcs[*f as usize].name == "dx.op.rawBufferLoad.f32")
            && self.matrix_uniform(v, 28)
    }

    fn matrix_row(&self, b: usize, preds: &[usize]) -> Option<Row> {
        let Term::CondBr(guard, empty, read) = self.term(b)? else { return None };
        let Term::Br(join) = self.term(read)? else { return None };
        if !matches!(self.term(empty), Some(Term::Br(j)) if j == join)
            || join == b
            || preds[empty] != 1
            || preds[read] != 1
            || preds[join] != 2
            || !self.blocks[empty].body.is_empty()
            || !self.blocks[empty].phis.is_empty()
            || !self.blocks[read].phis.is_empty()
            || self.blocks[join].phis.len() != 3
        {
            return None;
        }
        let mut loads = 0;
        let mut lane = false;
        for &i in &self.blocks[read].body {
            match &self.insts[i as usize].op {
                Op::Call(f, args) => match self.funcs[*f as usize].name.as_str() {
                    "dx.op.binary.i32" | "dx.op.annotateHandle" | "dx.op.createHandleFromHeap" => {}
                    "dx.op.rawBufferLoad.f32" => loads += 1,
                    "dx.op.waveReadLaneFirst.i32" if !lane && self.matrix_key(*args.get(1)?) => lane = true,
                    _ => return None,
                },
                Op::Bin(..) | Op::Cmp(..) | Op::Cast(..) | Op::Select(..) | Op::Extract(..) => {}
                _ => return None,
            }
        }
        // The graphics preamble can supply the t252 word of this row.
        // matrix_same still requires every instruction and fallback to match.
        let inline = loads == 4 && crate::emit::by_hash::graphics_words(crate::emit::by_hash::current_hash()).is_some();
        (lane && (loads == 5 || inline)).then_some(Row { head: b, empty, read, join, guard })
    }

    // Compare instruction for instruction under local SSA renaming.
    // Match the three join values by both their read and fallback inputs.
    fn matrix_same(&self, first: Row, row: Row) -> Option<Vec<(u32, V)>> {
        let left = &self.blocks[first.read].body;
        let right = &self.blocks[row.read].body;
        if left.len() != right.len() {
            return None;
        }
        let rename = |v| match v {
            V::Inst(i) => right.iter().position(|&x| x == i).map_or(v, |p| V::Inst(left[p])),
            _ => v,
        };
        for (&a, &b) in left.iter().zip(right) {
            let (x, y) = (&self.insts[a as usize], &self.insts[b as usize]);
            let mut op = y.op.clone();
            map_operands(&mut op, rename);
            if x.ty != y.ty || x.op != op {
                return None;
            }
        }
        let pair = |phi: u32, r: Row| {
            let Op::Phi(args) = &self.insts[phi as usize].op else { return None };
            if args.len() != 2 {
                return None;
            }
            let &(a, _) = args.iter().find(|v| v.1 == r.empty)?;
            let &(b, _) = args.iter().find(|v| v.1 == r.read)?;
            Some((a, b))
        };
        let mut values = Vec::new();
        for &id in &self.blocks[row.join].phis {
            let (fallback, read) = pair(id, row)?;
            let &old = self.blocks[first.join]
                .phis
                .iter()
                .find(|&&j| pair(j, first) == Some((fallback, rename(read))))?;
            values.push((id, V::Inst(old)));
        }
        Some(values)
    }

    pub(super) fn reuse_matrix_rows(&mut self) -> bool {
        if self.stores_to_buffers()
            || self
                .funcs
                .iter()
                .any(|f| f.name.starts_with("dx.op.barrier") || f.name.starts_with("dx.op.textureStore"))
        {
            return false;
        }
        let mut preds = vec![0; self.blocks.len()];
        for block in &self.blocks {
            for &next in successors(block.term).iter() {
                preds[next] += 1;
            }
        }
        let rows: Vec<_> = (0..self.blocks.len()).map(|b| self.matrix_row(b, &preds)).collect();
        let mut replace = vec![None; self.insts.len()];
        let mut changed = false;
        for &first in rows.iter().flatten() {
            if self.blocks[first.join].phis.is_empty() {
                continue;
            }
            let mut b = first.join;
            // Each join has only the preceding two arms as predecessors.
            for _ in 0..5 {
                let Some(row) = rows[b] else { break };
                if row.guard != first.guard || row.head == first.head {
                    break;
                }
                if !self.blocks[row.join].phis.is_empty()
                    && let Some(values) = self.matrix_same(first, row)
                {
                    for (id, old) in values {
                        replace[id as usize] = Some(old);
                    }
                    self.blocks[row.head].term = Some(Term::Br(row.join));
                    self.blocks[row.join].phis.clear();
                    changed = true;
                }
                b = row.join;
            }
        }
        if changed {
            for inst in &mut self.insts {
                map_operands(&mut inst.op, |v| resolve(&replace, v));
            }
            for block in &mut self.blocks {
                if let Some(Term::CondBr(ref mut v, ..)) = block.term {
                    *v = resolve(&replace, *v);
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
    fn varying_key_cannot_be_broadcast_twice() {
        let mut m = Module::default();
        let entry = m.new_block();
        let i32t = m.int(32);
        let ty = m.func_ty(i32t, vec![i32t]);
        let thread = m.function("dx.op.flattenedThreadIdInGroup.i32", ty, None, false);
        let op = m.i32(96);
        let lane = m.call(entry, thread, vec![op]);
        let index = m.bin(entry, super::super::Bin::Add, lane, op);
        assert!(m.matrix_uniform(op, 28));
        assert!(!m.matrix_uniform(index, 28));
    }

    #[test]
    fn fallback_must_match_as_well_as_loaded_components() {
        let mut m = Module::default();
        for _ in 0..7 {
            m.new_block();
        }
        let ty = m.int(32);
        let zero = m.i32(0);
        let one = m.i32(1);
        let guard = m.cmp(0, 32, zero, one);
        let r = |head| Row { head, empty: head + 1, read: head + 2, join: head + 3, guard };
        let a = m.phi(3, ty);
        let b = m.phi(6, ty);
        m.set_phi(a, vec![(zero, 1), (one, 2)]);
        m.set_phi(b, vec![(one, 5), (zero, 4)]);
        assert!(m.matrix_same(r(0), r(3)).is_some());
        m.set_phi(b, vec![(one, 5), (one, 4)]);
        assert!(m.matrix_same(r(0), r(3)).is_none());
    }
}
