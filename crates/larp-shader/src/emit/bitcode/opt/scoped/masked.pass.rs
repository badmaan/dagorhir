{
    // Remove inactive-lane values whose only consumers are guarded by the
    // same select. Keep effects, loads, control flow and lane operations intact.

    use super::{Bin, Cast, Module, Op, Term, V, for_each_operand, map_operands, resolve};

    // At most two required conditions per use. Losing a condition merely
    // retains the select. A join over multiple uses takes the intersection.
    #[derive(Clone, Copy, Default)]
    struct Guards([Option<(u32, bool)>; 2]);

    impl Guards {
        fn with(self, test: V, arm: bool) -> Self {
            let V::Inst(i) = test else { return self };
            if self.0.contains(&Some((i, arm))) {
                self
            } else {
                Self([Some((i, arm)), self.0[0]])
            }
        }

        fn arm(self, test: V) -> Option<bool> {
            self.0.into_iter().flatten().find_map(|(i, b)| (test == V::Inst(i)).then_some(b))
        }

        fn common(self, other: Self) -> Self {
            let mut items = self.0.into_iter().flatten().filter(|&c| other.0.contains(&Some(c)));
            Self([items.next(), items.next()])
        }
    }

    // Only total lane-local operations transmit a mask. In particular, a
    // shift count, address, divisor or conversion to int is never masked.
    fn local(m: &Module, op: &Op) -> bool {
        match op {
            Op::Bin(Bin::Add | Bin::Sub | Bin::Mul | Bin::And | Bin::Or | Bin::Xor, ..)
            | Op::Cast(Cast::Bitcast | Cast::Trunc | Cast::ZExt | Cast::SExt | Cast::SiToFp | Cast::UiToFp, _)
            | Op::Cmp(..) => true,
            Op::Call(f, args) if !args.is_empty() => matches!(
                (m.funcs[*f as usize].name.as_str(), m.int_k(args[0])),
                ("dx.op.unary.f32", Some((32, 6 | 7))) // abs, saturate
                    | ("dx.op.binary.f32", Some((32, 35 | 36)))
                    | ("dx.op.tertiary.f32", Some((32, 46)))
            ),
            _ => false,
        }
    }

    fn cleanup(m: &mut Module) -> bool {
        let count = m.insts.len();
        let mut owner = vec![usize::MAX; count];
        let mut demand = vec![None; count];
        let all = Guards::default();
        for (n, block) in m.blocks.iter().enumerate() {
            for &id in &block.body {
                owner[id as usize] = n;
            }
        }
        // All incoming edges, escaping values and terminators are observed
        // unconditionally. Nothing propagates around a loop or across blocks.
        for (n, block) in m.blocks.iter().enumerate() {
            let mut unconditional = |v| {
                if let V::Inst(i) = v {
                    demand[i as usize] = Some(all);
                }
            };
            if let Some(Term::CondBr(c, _, _)) = block.term {
                unconditional(c);
            }
            for &id in &block.phis {
                for_each_operand(&m.insts[id as usize].op, &mut unconditional);
            }
            for &id in &block.body {
                for_each_operand(&m.insts[id as usize].op, |v| {
                    if let V::Inst(i) = v && owner[i as usize] != n {
                        unconditional(v);
                    }
                });
            }
        }
        let mut repl = vec![None; count];
        let mut changed = false;
        for block in &m.blocks {
            // Process uses before definitions. For every replaced select, all
            // observations of its result agree on the selected arm.
            for &id in block.body.iter().rev() {
                let op = &m.insts[id as usize].op;
                let need = demand[id as usize].unwrap_or_default();
                let mut mark = |v, guards| {
                    if let V::Inst(i) = v {
                        let slot = &mut demand[i as usize];
                        *slot = Some(slot.map_or(guards, |old| old.common(guards)));
                    }
                };
                if let Op::Select(test, a, b) = *op {
                    if let Some(take) = need.arm(test) {
                        let v = if take { a } else { b };
                        repl[id as usize] = Some(v);
                        mark(v, need);
                        changed = true;
                    } else {
                        mark(test, need);
                        mark(a, need.with(test, true));
                        mark(b, need.with(test, false));
                    }
                } else {
                    let guards = if local(m, op) { need } else { all };
                    for_each_operand(op, |v| mark(v, guards));
                }
            }
        }
        if changed {
            for block in &m.blocks {
                for &id in &block.body {
                    map_operands(&mut m.insts[id as usize].op, |v| resolve(&repl, v));
                }
            }
        }
        changed
    }

    Pass {
        switch: "LARP_SHADER_MASKED",
        class: None,
        fold: None,
        cleanup: Some(cleanup),
    }
}
