//! Gather_Classified 2 and 18 read a common constant view on each ray
//! step. All 32 threads of a tile use the same descriptor and base. The
//! view is read unconditionally in the entry block and neither shader
//! writes buffers. Fetch the most reused rows there, two rows per thread.

use super::{Attr, Bin, Lower, MEETING_MODE, V};

/// Byte offsets of complete Load4s in both loops, in table 0 at 0xca0.
/// A pair of parallel loads covers the 64 rows most reused in the march.
const ROWS: [u32; 64] = [
    480, 496, 512, 528, 544, 624, 656, 720, 816, 848, 912, 944, 1008, 1088, 1104, 1152, 1184, 1952, 1968, 1984, 2000,
    2032, 2080, 2096, 2144, 2176, 2192, 2208, 2224, 2240, 2256, 2368, 2384, 2464, 2480, 2496, 2512, 2576, 2592, 2608,
    2624, 2640, 2880, 2960, 2976, 2992, 3008, 3024, 3040, 3088, 3104, 3120, 3136, 3152, 3200, 3216, 3232, 3248, 3264,
    3312, 3328, 3344, 3360, 3376,
];

fn index(byte: u32) -> Option<u32> {
    let row = ROWS.binary_search(&(byte & !15)).ok()? as u32;
    Some(row + 64 * (byte / 4 % 4))
}

impl Lower<'_> {
    fn fill_march_rows(&mut self, h: V, at: V) {
        let e = self.s.entry;
        let i32t = self.s.t.i32;
        let arr = self.s.m.array(64, i32t);
        let offsets: Vec<_> = ROWS.iter().map(|&o| self.s.m.i32(o)).collect();
        let init = self.s.m.aggregate(arr, &offsets);
        let table = self.s.m.constant_global("march_rows", init);
        self.s.lds_dwords = 256;
        let cache = self.s.lds();
        let thread = self
            .s
            .op(e, "flattenedThreadIdInGroup.i32", Attr::ReadNone, i32t, 96, &[]);
        for first in [0, 32] {
            let base = self.s.m.i32(first);
            let row = self.s.m.bin(e, Bin::Add, thread, base);
            let p = self.s.m.element(e, table, row);
            let offset = self.s.m.load(e, p);
            let byte = self.s.m.bin(e, Bin::Add, at, offset);
            // Same row-start clamp and mask as constants_row, even on a short SRV.
            let (iu, mask, align) = (self.s.m.undef(i32t), self.s.m.i8(15), self.s.m.i32(4));
            let data = self.s.op(
                e,
                "rawBufferLoad.f32",
                Attr::ReadOnly,
                self.s.t.res_ret,
                139,
                &[h, byte, iu, mask, align],
            );
            // One thread per row. Store each component in a separate 64-word plane.
            for j in 0..4 {
                let x = self.s.m.extract(e, data, j);
                let bits = self.s.m.cast(e, super::Cast::Bitcast, x, i32t);
                let plane = self.s.m.i32(64 * j);
                let slot = self.s.m.bin(e, Bin::Add, row, plane);
                let dest = self.s.m.element(e, cache, slot);
                self.s.m.store(e, dest, bits);
            }
        }
        let mode = self.s.m.i32(MEETING_MODE);
        self.s.op(e, "barrier", Attr::NoDuplicate, self.s.t.void, 80, &[mode]);
        self.march_rows = Some(cache);
    }

    pub(super) fn march_constants(&mut self, h: V, at: V, constant: Option<u32>, addr: V, count: u32) -> Vec<V> {
        if self.march_rows.is_none()
            && self.cur == self.s.entry
            && self.s.threads == Some([8, 4, 1])
            && self.s.lds_dwords == 0
        {
            self.fill_march_rows(h, at);
        }
        if let (Some(cache), Some(base)) = (self.march_rows, constant)
            && base.is_multiple_of(4)
            && (0..count).all(|k| index(base + 4 * k).is_some())
        {
            return (0..count)
                .map(|k| {
                    let i = self.s.m.i32(index(base + 4 * k).expect("cached row"));
                    let p = self.s.m.element(self.cur, cache, i);
                    self.s.m.load(self.cur, p)
                })
                .collect();
        }
        self.raw_constants_dwords(h, at, constant, addr, count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_march_component_has_one_writer_and_one_address() {
        let mut written = [None; 256];
        for lane in 0..32 {
            for row in [lane, lane + 32] {
                assert_eq!(ROWS[row] & 15, 0);
                for j in 0..4 {
                    let byte = ROWS[row] + j as u32 * 4;
                    let slot = 64 * j + row;
                    assert_eq!(written[slot].replace(byte), None);
                    assert_eq!(index(byte), Some(slot as u32));
                }
            }
        }
        for byte in (0..=3412).step_by(4) {
            assert_eq!(written.contains(&Some(byte)), index(byte).is_some());
        }
    }
}
