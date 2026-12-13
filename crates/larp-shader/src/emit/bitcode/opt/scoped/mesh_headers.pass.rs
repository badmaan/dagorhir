{
    // The mesh header and vertex attributes live in the title's direct root
    // SRV. Keep descriptor table loads, the heap and all samples untouched.
    use super::{Const, Module, Op, V, for_each_operand};
    use crate::emit::shader::{RAW_ACCESS_LIMIT, ROOT_CBV_SPACE};

    fn call<'a>(m: &'a Module, v: V, name: &str) -> Option<&'a [V]> {
        let V::Inst(i) = v else { return None };
        let Op::Call(f, args) = &m.insts[i as usize].op else { return None };
        (m.funcs[*f as usize].name == name).then_some(args)
    }

    // Require a direct read-only byte address binding in root space.
    fn root(m: &Module, h: V) -> Option<()> {
        let &[_, res, V::Const(properties)] = call(m, h, "dx.op.annotateHandle")? else { return None };
        let Const::Aggregate(props) = &m.consts[properties as usize].1 else { return None };
        if !props.iter().map(|&i| m.int_k(V::Const(i))).eq([Some((32, 11)), Some((32, 0))]) {
            return None;
        }
        let &[_, V::Const(bind), slot, _] = call(m, res, "dx.op.createHandleFromBinding")? else { return None };
        let Const::Aggregate(fields) = &m.consts[bind as usize].1 else { return None };
        let (32, t @ (2 | 3)) = m.int_k(slot)? else { return None };
        fields
            .iter()
            .map(|&i| m.int_k(V::Const(i)))
            .eq([Some((32, t)), Some((32, t)), Some((32, ROOT_CBV_SPACE.into())), Some((8, 0))])
            .then_some(())
    }

    fn read(m: &Module, i: u32) -> Option<(V, V, u64)> {
        let &[_, h, index, _, mask, align] = call(m, V::Inst(i), "dx.op.rawBufferLoad.f32")? else { return None };
        let (8, mask) = m.int_k(mask)? else { return None };
        if m.int_k(align) != Some((32, 4)) {
            return None;
        }
        let &[code, offset, cap] = call(m, index, "dx.op.binary.i32")? else { return None };
        if m.int_k(code) != Some((32, 40)) || m.int_k(cap) != Some((32, RAW_ACCESS_LIMIT.into())) {
            return None;
        }
        root(m, h)?;
        // Header bits cap the stride at 60, the index at 24 bits and
        // the stream offset at 33,554,428. Verify the bound on the actual
        // SSA expression instead of assuming any particular header bits.
        (m.byte_upper(offset, 10) <= RAW_ACCESS_LIMIT).then_some((h, offset, mask))
    }

    fn cleanup(m: &mut Module) -> bool {
        if m.stores_to_buffers() || m.funcs.iter().any(|f| f.name.starts_with("dx.op.barrier")) {
            return false;
        }
        // Only combine loads used for component zero. Never combine
        // aggregate, status or cross-block memory accesses.
        let mut eligible = vec![true; m.insts.len()];
        for b in &m.blocks {
            for &id in b.phis.iter().chain(&b.body) {
                let op = &m.insts[id as usize].op;
                if !matches!(op, Op::Extract(_, 0)) {
                    for_each_operand(op, |v| {
                        if let V::Inst(i) = v {
                            eligible[i as usize] = false
                        }
                    });
                }
            }
        }
        let mut changed = false;
        let mut redirects = vec![None; m.insts.len()];
        let mut words = Vec::new();
        for b in 0..m.blocks.len() {
            words.clear();
            for (pos, &i) in m.blocks[b].body.iter().enumerate() {
                let Some((h, offset, mask)) = read(m, i) else { continue };
                let Op::Call(_, args) = &mut m.insts[i as usize].op else { unreachable!() };
                args[2] = offset;
                changed = true;
                if mask == 1
                    && eligible[i as usize]
                    && let Some((32, k)) = m.int_k(offset)
                    && k <= 124
                    && k % 4 == 0
                {
                    words.push((h, k, pos, i))
                }
            }
            // Start at an original address, in the original block, at the
            // earliest contributing instruction. Every lane reads exactly
            // its original set of consecutive dwords, including short tails.
            words.sort_unstable();
            let mut rest = &words[..];
            while let Some(&(h, start, _, _)) = rest.first() {
                let mut n = 1;
                while n < rest.len().min(4) && rest[n].0 == h && rest[n].1 == start + 4 * n as u64 {
                    n += 1
                }
                if n > 1 {
                    let &(_, _, _, first) = rest[..n].iter().min_by_key(|w| w.2).unwrap();
                    let mask = m.i8((1 << n) - 1);
                    let address = m.i32(start as u32);
                    let Op::Call(_, args) = &mut m.insts[first as usize].op else { unreachable!() };
                    args[2] = address;
                    args[4] = mask;
                    for (channel, &(_, _, _, id)) in rest[..n].iter().enumerate() {
                        redirects[id as usize] = Some((V::Inst(first), channel as u32))
                    }
                }
                rest = &rest[n..];
            }
        }
        if changed {
            for inst in &mut m.insts {
                if let Op::Extract(V::Inst(i), 0) = inst.op
                    && let Some((first, k)) = redirects[i as usize]
                {
                    inst.op = Op::Extract(first, k)
                }
            }
        }
        changed
    }
    Pass { switch: "LARP_SHADER_MESH_HEADERS", class: None, fold: None, cleanup: Some(cleanup) }
}
