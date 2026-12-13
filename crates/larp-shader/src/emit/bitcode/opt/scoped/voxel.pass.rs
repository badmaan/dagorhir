{
    // The volume index is an unrestricted dword. Keep the scalar path for
    // every combination where an addition could wrap or the clamp could bind.
    use super::{Bin, Cast, Const, Module, Op, Term, V, for_each_operand, pred, successors};
    use crate::emit::shader::RAW_ACCESS_LIMIT;
    const N: usize = 19;
    fn op(m: &Module, v: V) -> Option<&Op> {
        let V::Inst(i) = v else { return None };
        Some(&m.insts[i as usize].op)
    }
    fn call<'a>(m: &'a Module, v: V, name: &str) -> Option<&'a [V]> {
        let Op::Call(f, args) = op(m, v)? else { return None };
        (m.funcs[*f as usize].name == name).then_some(args)
    }
    // Accept only the guarded scalar address emitted by the translator.
    fn word(m: &Module, id: u32) -> Option<(V, V, V, u32)> {
        let &[code, h, addr, V::Const(element), mask, align] = call(m, V::Inst(id), "dx.op.rawBufferLoad.f32")? else {
            return None;
        };
        if m.int_k(code) != Some((32, 139))
            || m.int_k(mask) != Some((8, 1))
            || m.int_k(align) != Some((32, 4))
            || !matches!(m.consts[element as usize].1, Const::Undef)
        {
            return None;
        }
        let &[_, _, V::Const(props)] = call(m, h, "dx.op.annotateHandle")? else { return None };
        let Const::Aggregate(p) = &m.consts[props as usize].1 else { return None };
        if !p.iter().map(|&i| m.int_k(V::Const(i))).eq([Some((32, 11)), Some((32, 0))]) {
            return None;
        }
        let &[code, capped, limit] = call(m, addr, "dx.op.binary.i32")? else { return None };
        if m.int_k(code) != Some((32, 40)) || m.int_k(limit) != Some((32, RAW_ACCESS_LIMIT.into())) {
            return None;
        }
        let &Op::Select(c, offset, sum) = op(m, capped)? else { return None };
        let &Op::Bin(Bin::Add, x, bias) = op(m, sum)? else { return None };
        if x != offset || !matches!(*op(m,c)?,Op::Cmp(pred::IULT,a,b) if a==sum && b==bias) {
            return None;
        }
        let mut base = offset;
        let mut delta = 0u32;
        while let Some(&Op::Bin(Bin::Add, v, k)) = op(m, base) {
            let (32, n) = m.int_k(k)? else { return None };
            delta = delta.checked_add(n as u32)?;
            base = v;
        }
        let &Op::Bin(Bin::Mul, _, stride) = op(m, base)? else { return None };
        (m.int_k(stride) == Some((32, 84))).then_some((base, bias, h, delta))
    }
    struct Plan {
        block: usize,
        from: usize,
        end: usize,
        base: V,
        bias: V,
        words: Vec<(u32, u32)>,
    }
    fn plan(m: &Module, b: usize) -> Option<Plan> {
        let body = &m.blocks[b].body;
        let (pos, (base, bias, h, _)) = body.iter().enumerate().find_map(|(p, &i)| {
            let w = word(m, i)?;
            (w.3 == 4).then_some((p, w))
        })?;
        // Include the leading sum, carry test, select and clamp. All operands
        // in the fast arm must already dominate the split point.
        let from = pos.checked_sub(4)?;
        let mut words = Vec::with_capacity(N);
        let mut private = vec![false; m.insts.len()];
        let mut moved = vec![false; m.insts.len()];
        let mut end = from;
        while words.len() < N {
            let &i = body.get(end)?;
            end += 1;
            let v = V::Inst(i);
            match *op(m, v)? {
                Op::Bin(Bin::Add, ..) | Op::Cmp(pred::IULT, ..) | Op::Select(..) => {}
                Op::Cast(Cast::Bitcast, x) if words.last().is_some_and(|&(_, e)| x == V::Inst(e)) => {
                    moved[i as usize] = true;
                    continue;
                }
                Op::Call(f, _) if m.funcs[f as usize].name == "dx.op.binary.i32" => {}
                Op::Call(..) if word(m, i)? == (base, bias, h, 4 * (words.len() + 1) as u32) => {
                    let &e = body.get(end)?;
                    if !matches!(m.insts[e as usize].op,Op::Extract(a,0) if a==v) {
                        return None;
                    }
                    moved[e as usize] = true;
                    words.push((i, e));
                    end += 1;
                }
                _ => return None,
            }
            private[i as usize] = true;
        }
        // Only scalar component zero and its bitcasts may escape the slow
        // arm. In particular exclude status users and shared address terms.
        let hidden = |x: V| matches!(x,V::Inst(i) if private[i as usize]);
        let delayed = |x: V| matches!(x,V::Inst(i) if moved[i as usize]);
        if [base, bias, h].into_iter().any(|v| hidden(v) || delayed(v)) {
            return None;
        }
        for block in &m.blocks {
            if matches!(block.term,Some(Term::CondBr(c,..)) if hidden(c)) {
                return None;
            }
            for &i in block.phis.iter().chain(&block.body) {
                if words.iter().any(|&(_, e)| e == i) {
                    continue;
                }
                // Joining an extract after the scalar block must not create
                // a backwards dependency in its old address computation.
                let inside = private[i as usize];
                let mut escape = false;
                for_each_operand(&m.insts[i as usize].op, |v| escape |= if inside { delayed(v) } else { hidden(v) });
                if escape {
                    return None;
                }
            }
        }
        Some(Plan { block: b, from, end, base, bias, words })
    }
    fn cleanup(m: &mut Module) -> bool {
        if m.stores_to_buffers() || m.funcs.iter().any(|f| f.name.starts_with("dx.op.barrier")) {
            return false;
        }
        let Some(Plan { block: b, from, end, base, bias, words }) = (0..m.blocks.len()).find_map(|b| plan(m, b)) else {
            return false;
        };
        let fast = m.new_block();
        let slow = m.new_block();
        let join = m.new_block();
        let tail = m.blocks[b].body.split_off(end);
        let window = m.blocks[b].body.split_off(from);
        let original = m.blocks[b].term.take();
        m.blocks[join].term = original;
        for &s in successors(original).iter() {
            for &id in &m.blocks[s].phis {
                if let Op::Phi(inc) = &mut m.insts[id as usize].op {
                    for (_, p) in inc.iter_mut() {
                        if *p == b {
                            *p = join
                        }
                    }
                }
            }
        }
        // The multiplication producing base may itself wrap. The two tests
        // prove every subsequent addition, including the last dword at +76.
        let start = m.bin(b, Bin::Add, base, bias);
        let limit = m.i32(RAW_ACCESS_LIMIT - 4 * N as u32);
        let carry = m.cmp(b, pred::IULT, start, bias);
        let high = m.cmp(b, pred::IUGT, start, limit);
        let exceptional = m.bin(b, Bin::Or, carry, high);
        m.terminate(b, Term::CondBr(exceptional, slow, fast));
        // Retain the original scalar path verbatim. Reuse each original
        // extract ID at the join to keep every consumer unchanged.
        for id in window {
            match m.insts[id as usize].op {
                Op::Cast(Cast::Bitcast, _) => m.blocks[join].body.push(id),
                Op::Extract(..) => {}
                _ => m.blocks[slow].body.push(id),
            }
        }
        for (j, group) in words.chunks(4).enumerate() {
            let Op::Call(f, mut args) = m.insts[group[0].0 as usize].op.clone() else { unreachable!() };
            let off = m.i32(4 + 16 * j as u32);
            args[2] = m.bin(fast, Bin::Add, start, off);
            args[4] = m.i8((1 << group.len()) - 1);
            let packed = m.call(fast, V::Func(f), args);
            for (c, &(r, e)) in group.iter().enumerate() {
                let yes = m.extract(fast, packed, c as u32);
                let no = m.extract(slow, V::Inst(r), 0);
                m.set_phi(V::Inst(e), vec![(yes, fast), (no, slow)]);
                m.blocks[join].phis.push(e);
            }
        }
        m.blocks[join].body.extend(tail);
        m.terminate(slow, Term::Br(join));
        m.terminate(fast, Term::Br(join));
        true
    }
    Pass { switch: "LARP_SHADER_VOXEL_RECORDS", class: None, fold: None, cleanup: Some(cleanup) }
}
