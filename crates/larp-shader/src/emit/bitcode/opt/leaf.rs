//! Pixel quad identities valid only under the converged exit proof.

use super::{Bin, Const, Module, Op, Term, Tree, V, successors};

impl Module {
    /// Only blocks run once by the full pixel quad. Reject back edges,
    /// discards, and multiple exits. Re-evaluate this after branch pruning.
    pub(super) fn leaf_exit(&self, tree: &Tree) -> Option<usize> {
        if self.funcs.iter().any(|f| f.name.starts_with("dx.op.discard")) {
            return None;
        }
        let mut seen = vec![false; self.blocks.len()];
        let mut exit = None;
        for &b in &tree.order {
            seen[b] = true;
            let term = self.blocks[b].term?;
            if successors(Some(term)).iter().any(|&s| seen[s]) {
                return None;
            }
            if matches!(term, Term::Ret) && exit.replace(b).is_some() {
                return None;
            }
        }
        exit
    }

    /// For this pixel program, exchanges of a literal zero in a block
    /// dominating the sole exit always read zero. Pruning the resulting
    /// constant branch exposes another such block on the next merge pass.
    /// Both operands of the float add must be literal positive zeros.
    /// Keep the helper-lane fallback paired with the first-lane broadcast.
    pub(super) fn leaf_zero(&self, i: u32) -> Option<V> {
        let zero = |x| self.int_k(x) == Some((32, 0));
        match &self.insts[i as usize].op {
            Op::Call(f, args) if self.funcs[*f as usize].name == "dx.op.quadOp.i32" => {
                let &[opcode, value, op] = args.as_slice() else { return None };
                (self.int_k(opcode) == Some((32, 123)) && zero(value) && matches!(self.int_k(op), Some((8, 0..=2))))
                    .then_some(value)
            }
            Op::Bin(Bin::Add, a, b) if a == b => {
                let V::Const(k) = *a else { return None };
                matches!(self.consts[k as usize].1, Const::Float(0)).then_some(*a)
            }
            Op::Select(V::Inst(c), own, V::Inst(first)) if zero(*own) => {
                let Op::Call(f, test) = &self.insts[*c as usize].op else { return None };
                let Op::Call(g, args) = &self.insts[*first as usize].op else { return None };
                (self.funcs[*f as usize].name == "dx.op.isHelperLane.i1"
                    && self.funcs[*g as usize].name == "dx.op.waveReadLaneFirst.i32"
                    && matches!(test.as_slice(), [op] if self.int_k(*op) == Some((32, 221)))
                    && matches!(args.as_slice(), [op, x] if self.int_k(*op) == Some((32, 118)) && x == own))
                    .then_some(*own)
            }
            _ => None,
        }
    }
}
