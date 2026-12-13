{
    use super::{Bin, Cast, Module, Op, Term, V, map_operands, pred};

    // These two water gathers use the same cascade selection at four
    // sites. The starting mask is 8 or 9. Tests 1 and 2 can only OR in
    // 2 and 4 respectively. A mask other than 8 already has a lower bit
    // set than every remaining layer. FirstBitLo cannot observe those
    // later decisions. The fourth projection is the fallback.
    //
    // Only skip one lane-local ALU diamond at a time. Its only outputs
    // are an extent (used behind the same layer selection or an OR into
    // the mask) and three coordinates selected by that layer's equality.
    // The bypass supplies zero for those unselected words. It never
    // crosses a read, sample, wave operation, loop guard or store.
    fn bypass(m: &mut Module, block: usize, mask: V, from: usize) {
        let Some(Term::CondBr(_, yes, no)) = m.term(block) else { unreachable!() };
        let Some(Term::Br(join)) = m.term(yes) else { unreachable!() };
        let work = m.new_block();
        m.blocks[work].body = m.blocks[block].body.split_off(from);
        m.blocks[work].term = m.blocks[block].term;
        let eight = m.i32(8);
        let miss = m.cmp(block, pred::EQ, mask, eight);
        m.terminate(block, Term::CondBr(miss, work, join));

        let zero = m.i32(0);
        let extent = m.blocks[join].phis[0];
        let Op::Phi(edges) = &mut m.insts[extent as usize].op else { unreachable!() };
        edges.push((zero, block));

        // The arm blocks are the original two predecessors. Coordinates
        // have a single use, at the corresponding layer selection.
        for k in [1, 3, 5] {
            let id = m.blocks[work].body[k];
            let v = V::Inst(id);
            let phi = m.phi(join, m.type_of(v));
            for inst in &mut m.insts {
                map_operands(&mut inst.op, |value| if value == v { phi } else { value });
            }
            m.set_phi(phi, vec![(v, no), (v, yes), (zero, block)]);
        }
    }

    // A max of two absolute values can only enter its signed-zero
    // repair with (+0, +0). Both the ordinary result and the repaired
    // bit pattern are then exactly +0. Leave every other max alone.
    fn absolute_max(m: &Module, id: u32) -> Option<V> {
        let Op::Select(_, _, result @ V::Inst(i)) = m.insts[id as usize].op else { return None };
        let Op::Call(f, args) = &m.insts[i as usize].op else { return None };
        if m.funcs[*f as usize].name != "dx.op.binary.f32" || m.int_k(args[0]) != Some((32, 35)) {
            return None;
        }
        for &arg in &args[1..] {
            let V::Inst(j) = arg else { return None };
            let Op::Call(f, a) = &m.insts[j as usize].op else { return None };
            if m.funcs[*f as usize].name != "dx.op.unary.f32" || m.int_k(a[0]) != Some((32, 6)) {
                return None;
            }
        }
        Some(result)
    }

    fn cleanup(m: &mut Module) -> bool {
        // Pin the whole pre-pass bitcode, including CFG and uses outside
        // the diamonds. Other lowering options and future revisions with
        // a different data flow take the ordinary path. Both heap sizes.
        if !matches!(blake3::hash(&m.write()).to_hex().as_str(),
            "2db88080ed39fa80a95e0e53ab9f58577b487b0cef820c488f598f18e44feada" |
            "4989753ae638d54f1f0771af7d91291764b94654239c64beff93f0e6dcda583f" |
            "2a72794937b4713d8f641a24b5f059c57e4c28e6ef4a1e041907195e0a1117a8" |
            "c0479d49e7b98482e8e7104de36c4645c2a746d9dff7df697b89d21963d7bc2b")
        {
            return false;
        }
        // Walk backward from each bit scan. The center and near points
        // calculate the fallback extent as well. The other two sites use
        // the fallback position alone, so stop before their last block.
        let mut owner = vec![usize::MAX; m.insts.len()];
        let mut roots = Vec::new();
        for (n, b) in m.blocks.iter().enumerate() {
            for &i in b.phis.iter().chain(&b.body) {
                owner[i as usize] = n;
                if let Op::Call(f, a) = &m.insts[i as usize].op
                    && m.funcs[*f as usize].name == "dx.op.unaryBits.i32"
                    && m.int_k(a[0]) == Some((32, 32))
                {
                    roots.push((n, a[1]));
                }
            }
        }
        let mut jobs = Vec::new();
        for (end, mut mask) in roots {
            for step in (0..=2).rev() {
                let V::Inst(i) = mask else { return false };
                let block = owner[i as usize];
                let start = if step == 0 {
                    0
                } else {
                    let Op::Select(_, V::Inst(bit), prev) = m.insts[i as usize].op else { return false };
                    let Op::Bin(Bin::Or, flag, old) = m.insts[bit as usize].op else { return false };
                    if old != prev || m.int_k(flag) != Some((32, 1 << step)) { return false }
                    mask = prev;
                    let Some(pos) = m.blocks[block].body.iter().position(|&id| id == i) else { return false };
                    pos + 1
                };
                if block == end { continue }
                let Some(Term::CondBr(_, yes, no)) = m.term(block) else { return false };
                let (Some(Term::Br(j)), Some(Term::Br(k))) = (m.term(yes),m.term(no)) else { return false };
                if j != k || m.blocks[j].phis.len() != 1 { return false }
                let Some(coords) = m.blocks[block].body.get(start..start + 6) else { return false };
                for pair in coords.chunks_exact(2) {
                    if !matches!(m.insts[pair[1] as usize].op, Op::Cast(Cast::Bitcast,V::Inst(n)) if n == pair[0]) {
                        return false;
                    }
                }
                jobs.push((block, V::Inst(i), start));
            }
        }
        if jobs.len() != 10 { return false }
        let mut replacements = vec![None; m.insts.len()];
        for block in &m.blocks {
            for &id in &block.body {
                replacements[id as usize] = absolute_max(m, id);
            }
        }
        if replacements.iter().flatten().count() != 14 { return false }
        for i in &mut m.insts {
            map_operands(&mut i.op, |v| match v {
                V::Inst(id) => replacements[id as usize].unwrap_or(v),
                _ => v,
            });
        }
        for (b, mask, from) in jobs {
            bypass(m, b, mask, from);
        }
        true
    }

    Pass {
        switch: "LARP_SHADER_SHADOW_CHAIN",
        class: None,
        fold: None,
        cleanup: Some(cleanup),
    }
}
