//! Reserve the exact mesh output before the vertex transform. Only the
//! existing count expression moves. Leave all culls and exports in place.
use super::{Bin, Module, Op, Term, V, dominates, for_each_operand, pred, successors};

impl Module {
    // A title meshlet stores count minus one in seven bits. This
    // exact expression yields 1..=128 for every possible source word.
    fn meshlet_count(&self, v: V) -> bool {
        let V::Inst(i) = v else { return false };
        let Op::Bin(Bin::Add, V::Inst(a), k) = self.insts[i as usize].op else {
            return false;
        };
        let Op::Bin(Bin::And, _, mask) = self.insts[a as usize].op else {
            return false;
        };
        self.int_k(k) == Some((32, 1)) && self.int_k(mask) == Some((32, 127))
    }

    pub(super) fn fold_meshlet_bounds(&mut self) -> bool {
        let mut changed = false;
        let zero = self.i32(0);
        let limit = self.i32(128);
        for i in 0..self.insts.len() {
            // A lane broadcast of a constant is the same constant.
            if let Op::Call(f, args) = &self.insts[i].op
                && self.funcs[*f as usize].name == "dx.op.waveReadLaneFirst.i32"
                && let [_, v @ V::Const(_)] = args.as_slice()
            {
                self.insts[i].op = Op::Bin(Bin::Add, *v, zero);
                changed = true;
                continue;
            }
            let Op::Cmp(p, a, b) = self.insts[i].op else {
                continue;
            };
            if (p == pred::EQ && b == zero && self.meshlet_count(a))
                || (p == pred::IULT && a == limit && self.meshlet_count(b))
            {
                self.insts[i].op = Op::Cmp(pred::IULT, zero, zero);
                changed = true;
            }
        }
        changed
    }

    pub(super) fn reserve_mesh_output(&mut self) {
        let mut owner = vec![usize::MAX; self.insts.len()];
        let mut call = None;
        for (b, block) in self.blocks.iter().enumerate() {
            for &i in block.phis.iter().chain(&block.body) {
                owner[i as usize] = b;
                if let Op::Call(f, _) = &self.insts[i as usize].op
                    && self.funcs[*f as usize].name == "dx.op.setMeshOutputCounts"
                    && call.replace((b, i)).is_some()
                {
                    return;
                }
            }
        }
        let Some((late, set)) = call else { return };
        let tree = self.dominator_tree();
        let mut take = vec![false; owner.len()];
        let mut todo = vec![set];
        let mut early = 0;
        // Stop at the count broadcasts or packed fields. Both locations
        // have the full group active. No memory operation moves.
        let mut source = false;
        while let Some(i) = todo.pop() {
            let n = i as usize;
            if take[n] {
                continue;
            }
            let op = &self.insts[n].op;
            let broadcast = matches!(op, Op::Call(f, _) if self.funcs[*f as usize].name == "dx.op.waveReadLaneFirst.i32");
            let b = owner[n];
            if !dominates(&tree.idom, b, late) {
                return;
            }
            if b != late && !self.meshlet_count(V::Inst(i)) {
                if !(broadcast
                    || matches!(op, Op::Bin(Bin::And, _, mask) if self.int_k(*mask)==Some((32,127))))
                {
                    return;
                }
                if dominates(&tree.idom, early, b) {
                    early = b;
                }
                source = true;
                continue;
            }
            if i != set && !broadcast && !matches!(op, Op::Bin(..) | Op::Cmp(..) | Op::Select(..)) {
                return;
            }
            take[n] = true;
            for_each_operand(op, |v| {
                if let V::Inst(id) = v {
                    todo.push(id)
                }
            });
        }
        if !source || early == late {
            return;
        }
        // Every returning path reaches both blocks. Reject even a
        // surrounding loop or an irreducible edge back to either of them.
        for (b, block) in self.blocks.iter().enumerate() {
            if matches!(block.term, Some(Term::Ret)) && !dominates(&tree.idom, late, b) {
                return;
            }
        }
        for target in [early, late] {
            let mut seen = vec![false; self.blocks.len()];
            let mut walk = vec![target];
            while let Some(b) = walk.pop() {
                for &to in successors(self.blocks[b].term).iter() {
                    if to == target {
                        return;
                    }
                    if !seen[to] {
                        seen[to] = true;
                        walk.push(to);
                    }
                }
            }
        }
        // Count increments can be in an intervening block. If already
        // available at the insertion point, keep their original position.
        let mut moved = Vec::new();
        for b in tree.order {
            if b != early && dominates(&tree.idom, early, b) {
                self.blocks[b].body.retain(|&i| {
                    if !take[i as usize] {
                        return true;
                    }
                    moved.push(i);
                    false
                });
            }
        }
        self.blocks[early].body.extend(moved);
    }
}
