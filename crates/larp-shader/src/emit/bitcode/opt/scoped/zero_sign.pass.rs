{
    use super::{Bin, Cast, Const, Module, Op, TypeDef, V, for_each_operand, map_operands, pred, resolve};

    fn op(m: &Module, v: V) -> Option<&Op> {
        let V::Inst(i) = v else { return None };
        Some(&m.insts[i as usize].op)
    }

    fn raw(m: &Module, v: V) -> Option<u32> {
        let V::Const(i) = v else { return None };
        match m.consts[i as usize].1 {
            Const::Float(k) => Some(k),
            _ => m.int_k(v).and_then(|(w, k)| (w == 32).then_some(k as u32)),
        }
    }

    // Peel representation-only casts. The operands of an integer AND/OR
    // and the floating values at the DXIL call may use opposite views.
    fn bits(m: &Module, v: V) -> V {
        match op(m, v) {
            Some(Op::Cast(Cast::Bitcast, w)) => *w,
            _ => v,
        }
    }

    fn same(m: &Module, a: V, b: V) -> bool {
        a == b || bits(m, a) == b || bits(m, b) == a || raw(m, a).is_some_and(|k| raw(m, b) == Some(k))
    }

    fn combine(m: &Module, kind: Bin, v: V, a: V, b: V) -> bool {
        let pair = |x, y| same(m, x, a) && same(m, y, b);
        if let Some(&Op::Bin(k, x, y)) = op(m, bits(m, v))
            && k == kind
            && (pair(x, y) || pair(y, x))
        {
            return true;
        }
        if a == b && same(m, v, a) {
            return true;
        }
        // Constant-folded a & 0 and a | 0.
        for (x, y) in [(a, b), (b, a)] {
            if raw(m, x) == Some(0) && same(m, v, if kind == Bin::Or { y } else { x }) {
                return true;
            }
        }
        false
    }

    // Recognise the entire signed-zero repair emitted by Lower::max_min.
    // On its true arm BOTH inputs are exactly +/-0, never denormals.
    fn repair(m: &Module, c: V, t: V, f: V) -> Option<(V, V)> {
        let Op::Call(func, args) = op(m, f)? else { return None };
        if m.funcs[*func as usize].name != "dx.op.binary.f32" {
            return None;
        }
        let &[code, a, b] = args.as_slice() else { return None };
        let k = match m.int_k(code)? {
            (32, 35) => Bin::And,
            (32, 36) => Bin::Or,
            _ => return None,
        };
        let &Op::Cmp(pred::EQ, v, z) = op(m, c)? else { return None };
        let &Op::Bin(Bin::And, ab, mask) = op(m, v)? else { return None };
        (raw(m, z) == Some(0)
            && raw(m, mask) == Some(0x7fff_ffff)
            && combine(m, Bin::Or, ab, a, b)
            && combine(m, k, t, a, b))
        .then_some((a, b))
    }

    fn positive_zero_only(m: &Module, v: V) -> bool {
        match op(m, v) {
            Some(Op::Call(f, args)) => {
                m.funcs[*f as usize].name == "dx.op.unary.f32" && m.int_k(args[0]) == Some((32, 6))
            }
            Some(Op::Cast(Cast::UiToFp, _)) => true,
            Some(Op::Bin(Bin::Mul, a, b)) => a == b,
            _ => raw(m, v).is_some_and(|k| k != 0x8000_0000),
        }
    }

    fn float(m: &Module, v: V) -> bool {
        m.types[m.type_of(v).0 as usize] == TypeDef::Float
    }

    fn zero_test(m: &Module, cond: V, x: V) -> bool {
        matches!(op(m,cond),Some(&Op::Cmp(pred::OEQ,y,z)) if y==x && raw(m,z)==Some(0))
    }

    // A legacy multiply chooses +0 when either operand compares equal
    // to zero. Track the checked operands if the product is seen through
    // exactly that one selection. Never assume a finite factor.
    fn guarded(m: &Module, user: u32, x: V, p: V) -> bool {
        let Op::Select(c, t, f) = m.insts[user as usize].op else { return false };
        if f != p || raw(m, t) != Some(0) {
            return false;
        }
        zero_test(m, c, x) || matches!(op(m,c),Some(&Op::Bin(Bin::Or,a,b)) if zero_test(m,a,x)||zero_test(m,b,x))
    }

    // For positive normal K and an unsigned conversion, zero can only
    // be +0 and K * (+0) already yields +0. If converted straight back
    // to an integer, even a flushed subnormal times |K| < 2^126
    // truncates to zero under both choices of denormal mode.
    fn legacy(m: &Module, c: V, t: V, f: V, integer: bool) -> bool {
        let Some(&Op::Bin(Bin::Mul, a, b)) = op(m, f) else { return false };
        if raw(m, t) != Some(0) || !float(m, f) {
            return false;
        }
        [(a, b), (b, a)].into_iter().any(|(k, x)| {
            let Some(k) = raw(m, k) else { return false };
            zero_test(m, c, x)
                && (((0x0080_0000..0x7f80_0000).contains(&k) && matches!(op(m, x), Some(Op::Cast(Cast::UiToFp, _))))
                    || (integer && (k & 0x7fff_ffff) < 0x7e80_0000))
        })
    }

    // Find all SSA values whose sign at zero can reach an observer.
    // Begin with unknown consumers (including every write, sample and
    // wave op). Propagate only through sign-preserving views, selections,
    // joins and precise additions. All other leaves explicitly ignore
    // the sign of +/-0. Reaching an integer sign test always stops a fold.
    fn observed(m: &Module, sole: &[Option<u32>]) -> Vec<bool> {
        let mut seen = vec![false; m.insts.len()];
        let mut work = vec![];
        let push = |v: V, seen: &mut [bool], work: &mut Vec<u32>| {
            if let V::Inst(i) = v
                && !seen[i as usize]
            {
                seen[i as usize] = true;
                work.push(i)
            }
        };
        let carries = |i: u32| match m.insts[i as usize].op {
            Op::Cast(Cast::Bitcast, _) | Op::Select(..) | Op::Phi(..) => true,
            Op::Bin(Bin::Add | Bin::Sub, _, _) => float(m, V::Inst(i)),
            _ => false,
        };
        for block in &m.blocks {
            for &i in &block.body {
                if carries(i) {
                    continue;
                }
                let op = &m.insts[i as usize].op;
                match op {
                    Op::Cmp(test, ..) if *test < 16 => continue,
                    Op::Cast(Cast::FpToUi | Cast::FpToSi, _) => continue,
                    Op::Bin(Bin::And, a, b)
                        if [*a, *b].into_iter().any(|x| raw(m, x).is_some_and(|k| k < 0x8000_0000)) =>
                    {
                        continue;
                    }
                    Op::Bin(Bin::Mul, a, b) if float(m, V::Inst(i)) => {
                        for x in [*a, *b] {
                            if a != b && !sole[i as usize].is_some_and(|u| guarded(m, u, x, V::Inst(i))) {
                                push(x, &mut seen, &mut work)
                            }
                        }
                        continue;
                    }
                    Op::Call(f, args)
                        if m.funcs[*f as usize].name == "dx.op.unary.f32"
                            && matches!(m.int_k(args[0]), Some((32, 6 | 21))) =>
                    {
                        continue;
                    }
                    _ => {}
                }
                for_each_operand(op, |v| push(v, &mut seen, &mut work));
            }
        }
        while let Some(i) = work.pop() {
            if !carries(i) {
                continue;
            }
            let op = &m.insts[i as usize].op;
            if let Op::Bin(_, a, b) = *op
                && [a, b].into_iter().any(|x| {
                    raw(m, x).is_some_and(|k| (k & 0x7fff_ffff) >= 0x0080_0000 && (k & 0x7fff_ffff) < 0x7f80_0000)
                })
            {
                continue;
            }
            for_each_operand(op, |v| push(v, &mut seen, &mut work))
        }
        seen
    }

    fn cleanup(m: &mut Module) -> bool {
        let mut uses = vec![None; m.insts.len()];
        let mut repeated = vec![false; m.insts.len()];
        for b in &m.blocks {
            for &i in b.phis.iter().chain(&b.body) {
                for_each_operand(&m.insts[i as usize].op, |v| {
                    if let V::Inst(j) = v {
                        let n = j as usize;
                        if uses[n].replace(i).is_some() {
                            repeated[n] = true
                        }
                    }
                })
            }
        }
        for (u, many) in uses.iter_mut().zip(repeated) {
            if many {
                *u = None
            }
        }
        let watch = observed(m, &uses);
        let mut replacements = vec![None; m.insts.len()];
        for block in &m.blocks {
            for &i in &block.body {
                let Op::Select(c, t, f) = m.insts[i as usize].op else { continue };
                let integer = uses[i as usize]
                    .is_some_and(|u| matches!(m.insts[u as usize].op, Op::Cast(Cast::FpToSi | Cast::FpToUi, _)));
                if legacy(m, c, t, f, integer) {
                    replacements[i as usize] = Some(f);
                }
                if let Some((a, b)) = repair(m, c, t, f)
                    && (!watch[i as usize]
                        || a == b
                        || [a, b].into_iter().any(|x| raw(m, x).is_some_and(|k| k & 0x7fff_ffff != 0))
                        || (positive_zero_only(m, a) && positive_zero_only(m, b)))
                {
                    replacements[i as usize] = Some(f);
                }
            }
        }
        if replacements.iter().all(Option::is_none) {
            return false;
        }
        for inst in &mut m.insts {
            map_operands(&mut inst.op, |v| resolve(&replacements, v))
        }
        true
    }
    Pass { switch: "LARP_SHADER_ZERO_SIGN", class: None, fold: None, cleanup: Some(cleanup) }
}
