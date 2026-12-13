{
    // Share the bounded address of a material record, then issue its
    // contiguous dwords together. The original reads may be out of order.
    use super::{Bin, Cast, Const, Module, Op, V, for_each_operand, pred};
    use crate::emit::shader::{
        CONSTANTS_REACH, RAW_ACCESS_LIMIT, ROOT_CBV_SPACE, SLOT_SHIFTS, SLOT_STRIDES_COUNT, SLOT_TABLES,
        heap_view_slot, view_heap_limit,
    };

    fn op(m: &Module, v: V) -> Option<&Op> {
        let V::Inst(i) = v else { return None };
        Some(&m.insts[i as usize].op)
    }

    fn call<'a>(m: &'a Module, v: V, name: &str) -> Option<&'a [V]> {
        let Op::Call(f, args) = op(m, v)? else { return None };
        (m.funcs[*f as usize].name == name).then_some(args.as_slice())
    }

    fn k(m: &Module, v: V) -> Option<u32> {
        let (32, n) = m.int_k(v)? else { return None };
        Some(n as u32)
    }

    fn minimum(m: &Module, v: V, limit: u32) -> Option<V> {
        let &[code, value, cap] = call(m, v, "dx.op.binary.i32")? else {
            return None;
        };
        (k(m, code)? == 40 && k(m, cap)? == limit).then_some(value)
    }

    fn word(m: &Module, v: V) -> Option<(V, V)> {
        let &[code, h, address, _, mask, align] = call(m, v, "dx.op.rawBufferLoad.f32")? else {
            return None;
        };
        (k(m, code)? == 139 && m.int_k(mask) == Some((8, 1)) && k(m, align)? == 4).then_some((h, address))
    }

    // Require the two host tables, their original indices, and the
    // corresponding heap view selection on the actual load.
    fn table(m: &Module, v: V, table: u8) -> Option<V> {
        let &Op::Cast(Cast::Bitcast, f) = op(m, v)? else {
            return None;
        };
        let &Op::Extract(load, 0) = op(m, f)? else {
            return None;
        };
        let (handle, addr) = word(m, load)?;
        let &[_, res, _] = call(m, handle, "dx.op.annotateHandle")? else {
            return None;
        };
        let &[_, V::Const(id), slot, _] = call(m, res, "dx.op.createHandleFromBinding")? else {
            return None;
        };
        let Const::Aggregate(fields) = &m.consts[id as usize].1 else {
            return None;
        };
        let t = u32::from(table);
        let actual = fields.iter().map(|&i| m.int_k(V::Const(i)));
        if k(m, slot)? != t
            || !actual.eq([
                Some((32, t.into())),
                Some((32, t.into())),
                Some((32, ROOT_CBV_SPACE.into())),
                Some((8, 0)),
            ])
        {
            return None;
        }
        let address = minimum(m, addr, RAW_ACCESS_LIMIT)?;
        let &Op::Bin(Bin::Shl, index, two) = op(m, address)? else {
            return None;
        };
        (k(m, two)? == 2).then_some(index)
    }

    fn listed(m: &Module, handle: V, shift: V) -> Option<()> {
        let &Op::Select(test, offset, raw) = op(m, shift)? else {
            return None;
        };
        let &Op::Bin(Bin::Shl, entry, four) = op(m, offset)? else {
            return None;
        };
        let &Op::Cmp(pred::NE, tag, zero) = op(m, test)? else {
            return None;
        };
        let &Op::Bin(Bin::LShr, source, top) = op(m, tag)? else {
            return None;
        };
        let &Op::Bin(Bin::LShr, addr, five) = op(m, table(m, entry, SLOT_TABLES)?)? else {
            return None;
        };
        let root = match *op(m, addr)? {
            Op::Bin(Bin::Add, base, offset) if k(m, offset)?.is_multiple_of(32) => base,
            _ => addr,
        };
        let &Op::Extract(row, _) = op(m, root)? else {
            return None;
        };
        call(m, row, "dx.op.cbufferLoadLegacy.i32")?;
        let index = table(m, raw, SLOT_SHIFTS)?;
        let &[_, res, _] = call(m, handle, "dx.op.annotateHandle")? else {
            return None;
        };
        let &[_, view, _, _] = call(m, res, "dx.op.createHandleFromHeap")? else {
            return None;
        };
        let sel = minimum(m, view, view_heap_limit())?;
        let &Op::Select(flag, heap, other) = op(m, sel)? else {
            return None;
        };
        (source == entry
            && other == entry
            && test == flag
            && k(m, zero)? == 0
            && k(m, top)? == 31
            && k(m, four)? == 4
            && k(m, five)? == 5
            && k(m, heap)? == heap_view_slot()
            && heap_view_slot() <= view_heap_limit()
            && minimum(m, index, SLOT_STRIDES_COUNT - 1)? == entry)
            .then_some(())
    }

    fn field(m: &Module, id: u32) -> Option<((V, V, V, u32), u32)> {
        let (h, addr) = word(m, V::Inst(id))?;
        let &Op::Call(clamp, _) = op(m, addr)? else {
            return None;
        };
        let guard = minimum(m, addr, RAW_ACCESS_LIMIT)?;
        let &Op::Select(test, offset, sum) = op(m, guard)? else {
            return None;
        };
        let &Op::Bin(Bin::Add, raw, shift) = op(m, sum)? else {
            return None;
        };
        if offset != raw || !matches!(*op(m,test)?, Op::Cmp(pred::IULT,x,y) if x==sum && y==shift) {
            return None;
        }
        let (mut base, mut delta) = (offset, 0u32);
        while let Some(&Op::Bin(Bin::Add, v, n)) = op(m, base) {
            delta = delta.checked_add(k(m, n)?)?;
            base = v;
        }
        let &Op::Bin(Bin::Mul, _, stride) = op(m, base)? else {
            return None;
        };
        if !k(m, stride)?.is_multiple_of(4)
            || !delta.is_multiple_of(4)
            || delta > RAW_ACCESS_LIMIT - CONSTANTS_REACH as u32
            || m.byte_upper(base, 12) > CONSTANTS_REACH as u32 - 12
        {
            return None;
        }
        Some(((base, shift, h, clamp), delta))
    }

    fn cleanup(m: &mut Module) -> bool {
        const { assert!(CONSTANTS_REACH < RAW_ACCESS_LIMIT as u64 && RAW_ACCESS_LIMIT < 1 << 31) }
        if m.stores_to_buffers() || m.funcs.iter().any(|f| f.name.starts_with("dx.op.barrier")) {
            return false;
        }
        let mut ok = vec![true; m.insts.len()];
        for block in &m.blocks {
            for &i in block.phis.iter().chain(&block.body) {
                let op = &m.insts[i as usize].op;
                if !matches!(op, Op::Extract(_, 0)) {
                    for_each_operand(op, |v| {
                        if let V::Inst(j) = v {
                            ok[j as usize] = false;
                        }
                    });
                }
            }
        }
        let mut changed = false;
        let mut replace = vec![None; ok.len()];
        let mut fields = Vec::new();
        let mut plan = vec![None; ok.len()];
        for b in 0..m.blocks.len() {
            fields.clear();
            for (pos, &id) in m.blocks[b].body.iter().enumerate() {
                if ok[id as usize]
                    && let Some((key, offset)) = field(m, id)
                {
                    fields.push((key, offset, pos, id));
                }
            }
            fields.sort_unstable();
            let mut caps = Vec::new();
            for rec in fields.chunk_by(|a, b| a.0 == b.0) {
                let (base, shift, h, clamp) = rec[0].0;
                if rec.len() < 2 || listed(m, h, shift).is_none() {
                    continue;
                }
                let group = caps.len();
                caps.push((base, shift, clamp, None));
                let mut rest = rec;
                while !rest.is_empty() {
                    let mut n = 1;
                    let delta = rest[0].1;
                    while n < rest.len().min(4) && rest[n].1 == delta + 4 * n as u32 {
                        n += 1;
                    }
                    let (_, _, _, first) = *rest[..n].iter().min_by_key(|w| w.2).unwrap();
                    plan[first as usize] = Some((group, delta, n));
                    for (j, &(_, _, _, id)) in rest[..n].iter().enumerate() {
                        replace[id as usize] = Some((V::Inst(first), j as u32));
                    }
                    rest = &rest[n..];
                }
            }
            if caps.is_empty() {
                continue;
            }
            changed = true;
            let body = std::mem::take(&mut m.blocks[b].body);
            for id in body {
                if let Some((group, delta, n)) = plan[id as usize] {
                    let (base, shift, f, shared) = &mut caps[group];
                    // For a plain view shift <= 12, so the cap is unreachable.
                    // For a tagged view any affected dword was and remains
                    // outside CONSTANTS_REACH. The sum cannot wrap, and
                    // the last component never exceeds RAW_ACCESS_LIMIT.
                    let start = *shared.get_or_insert_with(|| {
                        let code = m.i32(40);
                        let cap = m.i32(CONSTANTS_REACH as u32);
                        let sum = m.bin(b, Bin::Add, *base, *shift);
                        m.call(b, V::Func(*f), vec![code, sum, cap])
                    });
                    let at = if delta == 0 {
                        start
                    } else {
                        let d = m.i32(delta);
                        m.bin(b, Bin::Add, start, d)
                    };
                    let mask = m.i8((1 << n) - 1);
                    let Op::Call(_, args) = &mut m.insts[id as usize].op else {
                        unreachable!()
                    };
                    args[2] = at;
                    args[4] = mask;
                }
                m.blocks[b].body.push(id);
            }
        }
        if changed {
            for inst in &mut m.insts {
                if let Op::Extract(V::Inst(id), 0) = inst.op
                    && let Some((first, channel)) = replace[id as usize]
                {
                    inst.op = Op::Extract(first, channel);
                }
            }
        }
        changed
    }

    Pass {
        switch: "LARP_SHADER_MATERIAL_GROUPS",
        class: None,
        fold: None,
        cleanup: Some(cleanup),
    }
}
