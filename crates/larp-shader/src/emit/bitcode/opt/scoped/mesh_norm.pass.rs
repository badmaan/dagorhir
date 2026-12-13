{
    use super::{Bin, Cast, Const, Module, Op, TypeDef, V, pred};

    fn op(m: &Module, v: V) -> Option<&Op> {
        let V::Inst(i) = v else { return None };
        Some(&m.insts[i as usize].op)
    }

    fn is_float(m: &Module, v: V, x: f32) -> bool {
        matches!(v, V::Const(i) if matches!(m.consts[i as usize].1, Const::Float(k) if k == x.to_bits()))
    }

    // Recognize the complete quotient graph emitted by Lower::norm_quotient.
    // In particular do not rewrite a multiply by a similar constant on its own.
    fn quotient(m: &Module, result: V, width: u32) -> Option<V> {
        let k = |v, n| m.int_k(v) == Some((32, n));
        let bin = |v, kind| match *op(m, v)? {
            Op::Bin(inst, x, y) if inst == kind => Some((x, y)),
            _ => None,
        };
        let imm = |v, kind, n| {
            let (x, c) = bin(v, kind)?;
            k(c, n).then_some(x)
        };
        let cast = |v, kind| match *op(m, v)? {
            Op::Cast(inst, x) if inst == kind => Some(x),
            _ => None,
        };
        let (val, scale) = bin(result, Bin::Mul)?;
        let bits = cast(scale, Cast::Bitcast)?;
        let shift = imm(imm(bits, Bin::Shl, 23)?, Bin::Add, 95)?;
        let (hi, up) = bin(cast(val, Cast::UiToFp)?, Bin::Add)?;
        let (q, s) = bin(hi, Bin::LShr)?;
        let (twice, t) = bin(imm(up, Bin::And, 1)?, Bin::LShr)?;
        if s != shift || t != shift || imm(twice, Bin::Shl, 1)? != q {
            return None;
        }
        let &Op::Select(test, z, diff) = op(m, shift)? else { return None };
        let &Op::Cmp(pred::IULT, x, cap) = op(m, test)? else { return None };
        if !k(z, 0) || x != q || !k(cap, 1 << 24) {
            return None;
        }
        let e = imm(imm(diff, Bin::Sub, 142)?, Bin::LShr, 23)?;
        let high = cast(cast(e, Cast::Bitcast)?, Cast::UiToFp)?;
        if imm(high, Bin::LShr, 8)? != q {
            return None;
        }

        let d = (1u64 << width) - 1;
        let r = (1u64 << 32) % d;
        let (product, tail) = if r == 1 {
            (q, None)
        } else {
            let (product, rem) = bin(q, Bin::Add)?;
            (product, Some(imm(imm(rem, Bin::UDiv, d)?, Bin::Mul, r)?))
        };
        let a = imm(product, Bin::Mul, (1u64 << 32) / d)?;
        tail.is_none_or(|x| x == a).then_some(a)
    }

    fn field(m: &Module, id: u32) -> Option<(V, u32, Option<V>)> {
        let Op::Select(test, c, value) = m.insts[id as usize].op else { return None };
        let &Op::Cmp(p, a, limit) = op(m, test)? else { return None };
        let k = |v, n: u32| m.int_k(v) == Some((32, u64::from(n)));
        if m.types[m.type_of(a).0 as usize] != TypeDef::Int(32) {
            return None;
        }
        if p == pred::EQ && is_float(m, c, 1.) {
            let (32, top @ (3 | 255 | 1023)) = m.int_k(limit)? else { return None };
            let w = top.count_ones();
            if m.byte_upper(a, 1) > top as u32 {
                return None;
            }
            return (quotient(m, value, w)? == a).then_some((a, w, None));
        }
        if p != pred::SLE || !k(limit, (-32767i32) as u32) || !is_float(m, c, -1.) {
            return None;
        }
        let &Op::Bin(Bin::AShr, _, count) = op(m, a)? else { return None };
        let &Op::Select(high, one, bits) = op(m, value)? else { return None };
        let &Op::Cmp(pred::SGE, x, max) = op(m, high)? else { return None };
        if !k(count, 16) || x != a || !k(max, 32767) || !is_float(m, one, 1.) {
            return None;
        }
        let &Op::Cast(Cast::Bitcast, word) = op(m, bits)? else { return None };
        let &Op::Bin(Bin::Or, mag, sign) = op(m, word)? else { return None };
        let &Op::Cast(Cast::Bitcast, q) = op(m, mag)? else { return None };
        let &Op::Select(neg, bit, zero) = op(m, sign)? else { return None };
        let &Op::Cmp(pred::SLT, y, z) = op(m, neg)? else { return None };
        if !k(bit, 1 << 31) || !k(zero, 0) || y != a || z != zero {
            return None;
        }
        let abs = quotient(m, q, 15)?;
        let &Op::Select(cond, minus, src) = op(m, abs)? else { return None };
        let &Op::Bin(Bin::Sub, zz, v) = op(m, minus)? else { return None };
        if cond != neg || src != a || zz != zero || v != a {
            return None;
        }
        Some((a, 15, Some(test)))
    }

    // Let B be the largest multiple of w <= 24 and X = a*(2^B-1)/(2^w-1).
    // X is an integer with at most 24 significant bits. Convert exactly.
    // The desired quotient is X*2^-B plus M/(2^B-1) ulps, M the integer
    // significand of X. For B=24 the correction always rounds to 1. For
    // B=15 and 20 the rounded correction equals round-half-up(M/2^B)
    // for each reachable M, checked exhaustively. Subtract the exponent
    // bias in the same integer add. Zero and negative saturation are explicit.
    fn replacement(m: &mut Module, b: usize, a: V, w: u32, low: Option<V>) -> Op {
        let bits = (24 / w) * w;
        let rep = ((1u32 << bits) - 1) / ((1 << w) - 1);
        let int = m.int(32);
        let float = m.float();
        let x = if rep == 1 {
            a
        } else {
            let n = m.i32(rep);
            m.bin(b, Bin::Mul, a, n)
        };
        let f = m.cast(b, if low.is_some() { Cast::SiToFp } else { Cast::UiToFp }, x, float);
        let raw = m.cast(b, Cast::Bitcast, f, int);
        let adjust = if bits == 24 {
            m.i32(1u32.wrapping_sub(bits << 23))
        } else {
            let mask = m.i32(0x7f_ffff);
            let half = m.i32(1 << (bits - 1));
            let k = m.i32(bits);
            let base = m.i32((1u32 << (23 - bits)).wrapping_sub(bits << 23));
            let frac = m.bin(b, Bin::And, raw, mask);
            let biased = m.bin(b, Bin::Add, frac, half);
            let delta = m.bin(b, Bin::LShr, biased, k);
            m.bin(b, Bin::Add, delta, base)
        };
        let corrected = m.bin(b, Bin::Add, raw, adjust);
        let zero = m.i32(0);
        let empty = m.cmp(b, pred::EQ, a, zero);
        let out = m.select(b, empty, zero, corrected);
        if let Some(test) = low {
            let f = m.cast(b, Cast::Bitcast, out, float);
            let minus_one = m.f32((-1f32).to_bits());
            Op::Select(test, minus_one, f)
        } else {
            Op::Cast(Cast::Bitcast, out)
        }
    }

    fn cleanup(m: &mut Module) -> bool {
        let mut changed = false;
        for b in 0..m.blocks.len() {
            if !m.blocks[b].body.iter().any(|&id| field(m, id).is_some()) {
                continue;
            }
            let body = std::mem::take(&mut m.blocks[b].body);
            for id in body {
                if let Some((a, w, low)) = field(m, id) {
                    m.insts[id as usize].op = replacement(m, b, a, w, low);
                    changed = true;
                }
                m.blocks[b].body.push(id);
            }
        }
        changed
    }

    Pass { switch: "LARP_SHADER_MESH_NORM", class: None, fold: None, cleanup: Some(cleanup) }
}
