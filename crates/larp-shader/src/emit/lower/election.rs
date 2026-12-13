// Exactly one of the two full waves contains group thread 0. Assign
// that wave the first half, one of the two possible orders of the
// counter below. Only the vote identifies the wave, never the order
// of physical thread indices within a wave. Keep the LDS reservation
// so all other shared indices and exchange banks remain unchanged.
{
    let zero = self.s.m.i32(0);
    let k32 = self.s.m.i32(32);
    let flat = self.s.op(e, "flattenedThreadIdInGroup.i32", Attr::ReadNone, i32t, 96, &[]);
    let first = self.s.m.cmp(e, pred::EQ, flat, zero);
    let low = self.s.op(e, "waveAnyTrue", Attr::NoUnwind, self.s.t.i1, 113, &[first]);
    let base = self.s.m.select(e, low, zero, k32);
    self.s.flags |= flags::WAVE_OPS;
    self.wave_base = Some(base);
    Some(base)
}
