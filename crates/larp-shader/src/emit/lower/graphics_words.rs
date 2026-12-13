//! The hot graphics programs reserve the first two root-constant rows
//! without reading them. Bind their most reused fixed table words here.
//! One uniform fallback covers a missing table, preserving the old t252
//! lookup even when the title left a root unset.
use super::{Bin, HwStage, Lower, RootType, Term, UserData, V, pred};
use crate::emit::shader::USER_TABLE_ENTRY;
pub(super) struct Words {
    base: V,
    reads: Vec<(u32, V)>,
}
impl Words {
    pub(super) fn at(&self, addr: V, bytes: u32) -> Option<V> {
        if self.base != addr {
            return None;
        }
        self.reads.iter().find_map(|&(key, word)| (key == bytes).then_some(word))
    }
}
impl Lower<'_> {
    pub(super) fn start_graphics_words(&mut self, slot: u8, entries: &[u8]) -> Option<Box<Words>> {
        let n = self.x.native;
        if !matches!(n.stage, HwStage::Ms | HwStage::Ps)
            || self.user_first() != 0
            || entries.is_empty()
            || entries.len() > 8
            || self.user_reads.keys().any(|&index| index < 8)
            || n.layout.iter().any(|p| p.sgprs != 0 && p.user_data < 8)
            || !entries.iter().all(|&entry| {
                n.used.iter().any(|u| {
                    u.root == RootType::Table && u.slot == slot && u.table_offset_dwords / 8 == u32::from(entry)
                })
            })
        {
            return None;
        }

        let &(value, _, _) = self.x.res.params.iter().find(|&&(_, p, d)| {
            d == 0 && n.layout.get(p).is_some_and(|r| r.root == RootType::Table && r.slot == slot)
        })?;
        // Match the exact root value below. A table that exists only through
        // a computed base does not qualify for this direct read.
        let base = self.i32_of(value).ok()?;
        let mut reads = Vec::with_capacity(entries.len());
        for (index, &k) in entries.iter().enumerate() {
            let (index, dword) = (index as u32, u32::from(k));
            self.user_reads
                .insert(index, UserData { index, slot, root: RootType::Other(USER_TABLE_ENTRY), dword });
            reads.push((dword * 32, self.user_at(index)));
        }
        // The host initializes all inline words to zero. Only a bound
        // view table writes them, all from the final adapted list. Zero
        // is also a valid slot; in that case the old lookup works too.
        let entry = self.cur;
        let slow = self.s.m.new_block();
        let join = self.s.m.new_block();
        let zero = self.s.m.i32(0);
        let valid = self.s.m.cmp(entry, pred::NE, reads[0].1, zero);
        self.s.m.terminate(entry, Term::CondBr(valid, join, slow));
        self.cur = slow;
        for (bytes, word) in &mut reads {
            let offset = self.s.m.i32(*bytes);
            let addr = self.s.m.bin(slow, Bin::Add, base, offset);
            let from_list = self.heap_slot(RootType::Table, addr, false);
            let phi = self.s.m.phi(join, self.s.t.i32);
            self.s.m.set_phi(phi, vec![(*word, entry), (from_list, slow)]);
            *word = phi;
        }
        self.s.m.terminate(slow, Term::Br(join));
        self.cur = join;
        Some(Box::new(Words { base, reads }))
    }
}
