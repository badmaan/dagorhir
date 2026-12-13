{
    // Exact predicates for the lighting shaders. The original floating operations
    // and operand order remain intact, including legacy products with NaN or infinity.

    use super::{Bin, Cast, Const, Module, Op, TypeDef, V, pred};

    // Compare the representation, not the float. This also works on hosts that
    // flush subnormals. Preserve the general decoder for all other class masks.
    fn class(m: &mut Module, block: usize, x: V, mask: V, f16: bool) -> Option<V> {
        if f16 {
            return None;
        }
        let (32, mask) = m.int_k(mask)? else { return None };
        let (test, limit) = match mask & 0x3ff {
            0x204 => (pred::EQ, 0x7f80_0000),   // both infinities
            0x003 => (pred::IUGT, 0x7f80_0000), // both NaN classes
            0x1f8 => (pred::IULT, 0x7f80_0000), // all finite classes
            _ => return None,
        };
        let magnitude = m.i32(0x7fff_ffff);
        let abs = m.bin(block, Bin::And, x, magnitude);
        let limit = m.i32(limit);
        Some(m.cmp(block, test, abs, limit))
    }

    fn bits(m: &Module, v: V) -> Option<u32> {
        let V::Const(id) = v else { return None };
        match m.consts[id as usize].1 {
            Const::Float(b) => Some(b),
            _ => m.int_k(v).and_then(|(w,k)| (w == 32).then_some(k as u32)),
        }
    }

    fn op(m: &Module, v: V) -> Option<&Op> {
        let V::Inst(i) = v else { return None };
        Some(&m.insts[i as usize].op)
    }

    // A signed zero need only be repaired if one operand could be +0 and
    // the other -0. A normal constant forces the representation test to fail.
    fn nonzero(m: &Module, x: V, depth: usize) -> bool {
        if let Some(k) = bits(m, x) {
            return (k & 0x7f80_0000) != 0;
        }
        if depth == 0 {
            return false;
        }
        let test = |v| nonzero(m, v, depth - 1);
        let uint = |v| matches!(op(m,v), Some(Op::Cast(Cast::UiToFp,_)));
        match op(m, x) {
            Some(Op::Cast(Cast::Bitcast, v)) => test(*v),
            Some(Op::Select(_, a, b)) => test(*a) && test(*b),
            Some(Op::Bin(Bin::Or, a, b)) => test(*a) || test(*b),
            Some(Op::Bin(Bin::Add, a, b)) if m.types[m.type_of(x).0 as usize] == TypeDef::Float => {
                // Pixel centers are n + 0.5, n unsigned.
                (bits(m,*a)==Some(0x3f00_0000) && uint(*b))
                    || (bits(m,*b)==Some(0x3f00_0000) && uint(*a))
            }
            Some(Op::Call(f,args)) => match (m.funcs[*f as usize].name.as_str(),args.as_slice()) {
                ("dx.op.unary.f32", [code,a]) if m.int_k(*code)==Some((32,6)) => test(*a),
                ("dx.op.binary.f32", [code,a,b]) if m.int_k(*code)==Some((32,35)) =>
                    [*a,*b].into_iter().any(|k| matches!(bits(m,k),Some(0x0080_0000..=0x7f80_0000))),
                ("dx.op.tertiary.f32", [code,a,b,c]) if m.int_k(*code)==Some((32,46)) => {
                    // 2/255 * n - 1 for an unsigned integer n. The nearest
                    // values are at 127 and 128, each farther than 1/256
                    // from zero even if the MAD rounds the product first.
                    bits(m,*a)==Some(0x3c00_8081) && uint(*b) && bits(m,*c)==Some(0xbf80_0000)
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn fold(m: &mut Module, i: u32, _changed: &mut bool) -> Option<V> {
        match m.insts[i as usize].op {
            Op::Cmp(pred::OEQ, x, c) if bits(m,c)==Some(0) && nonzero(m,x,4) => Some(m.bool(false)),
            Op::Cmp(pred::EQ, x, c) if m.int_k(c)==Some((32,0)) => {
                let &Op::Bin(Bin::And, v, mask) = op(m,x)? else { return None };
                if bits(m,mask)==Some(0x7fff_ffff) && nonzero(m,v,5) {
                    return Some(m.bool(false));
                }
                None
            }
            _ => None,
        }
    }

    Pass {
        switch: "LARP_SHADER_FLOAT_GUARDS",
        class: Some(class),
        fold: Some(fold),
        cleanup: None,
    }
}
