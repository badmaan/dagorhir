//! A submission takes a prefix of the sequence space across all lanes.
//! Map sequence numbers to their rank in that prefix. Holes are possible
//! when a reserved range wasn't used in full. Never allocate by an
//! unbounded sequence difference or move an item until ranks are unique.

use std::cell::RefCell;

thread_local! {
    static RANKS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn order<T>(items: &mut [T], seq: impl Fn(&T) -> u64) -> bool {
    if items.len() < 64 {
        items.sort_by_key(seq);
        return false;
    }
    let mut lo = u64::MAX;
    let mut hi = 0;
    let mut ordered = true;
    for item in &*items {
        let key = seq(item);
        ordered &= key >= hi;
        lo = lo.min(key);
        hi = hi.max(key);
    }
    if ordered {
        return true;
    }
    let dense = hi - lo < 2 * items.len() as u64
        && RANKS.with_borrow_mut(|rank| {
            rank.clear();
            rank.resize((hi - lo) as usize + 1, 0);
            let index = |item: &T| (seq(item) - lo) as usize;
            for item in &*items {
                let present = &mut rank[index(item)];
                if *present != 0 {
                    return false;
                }
                *present = 1;
            }
            let mut next = 0;
            for slot in rank.iter_mut() {
                let count = *slot;
                *slot = next;
                next += count;
            }
            // Every swap puts one item in its final place. No staging buffer
            // is cloned or retired here, even on the sparse fallback.
            for i in 0..items.len() {
                loop {
                    let to = rank[index(&items[i])];
                    if i == to {
                        break;
                    }
                    items.swap(i, to);
                }
            }
            true
        });
    if !dense {
        items.sort_by_key(seq);
    }
    dense
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_stable_sort() {
        for n in [0, 1, 63, 64, 65, 512, 4096] {
            for stride in [0, 1, 2, 19] {
                let mut items: Vec<_> = (0..n).rev().map(|i| (u64::MAX - i * stride, i)).collect();
                items[0..n as usize / 2].reverse();
                let mut expected = items.clone();
                expected.sort_by_key(|q| q.0);
                super::order(&mut items, |q| q.0);
                assert_eq!(items, expected);
            }
        }
        let mut items: Vec<_> = (0..256).rev().map(|i| (i % 255, i)).collect();
        let mut expected = items.clone();
        expected.sort_by_key(|q| q.0);
        assert!(!super::order(&mut items, |q| q.0));
        assert_eq!(items, expected);
        items[0].0 = u64::MAX;
        assert!(!super::order(&mut items, |q| q.0));
        assert!(items.is_sorted_by_key(|q| q.0));
    }
}
