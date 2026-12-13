{
    // For an all-ones mask, the popcount is exactly the
    // number of earlier lanes in the selected half.
    let hi = name == "v_mbcnt_hi_u32_b32";
    let (n, z) = (k(self, 32), k(self, 0));
    let count = if self.wave() == 32 {
        if hi { z } else { lane }
    } else if hi {
        let upper = self.s.m.cmp(c, pred::IUGE, lane, n);
        let past = self.s.m.bin(c, Bin::Sub, lane, n);
        self.s.m.select(c, upper, past, z)
    } else {
        self.s.op(c, "binary.i32", Attr::ReadNone, self.s.t.i32, 40, &[lane, n])
    };
    self.s.m.bin(c, Bin::Add, count, b)
}
