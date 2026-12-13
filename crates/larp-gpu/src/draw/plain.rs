//! A change to one view should not clone the references of thousands of
//! unrelated GPU-only copies. Keep counts in Picks, with an immutable
//! per-bucket set of pins shared by the submissions that still name them.
//! Mirrored memory and objects with CPU-write tracking stay on the range path.
use crate::host::FastMap;
use crate::shadow::Shadow;
use std::sync::{Arc, OnceLock};

const BUCKETS: usize = 128;
type Pins = FastMap<usize, Arc<Shadow>>;

fn bucket(key: usize) -> usize {
    (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (usize::BITS - BUCKETS.trailing_zeros())) as usize
}

#[derive(Default)]
pub(super) struct PlainCopies {
    counts: FastMap<usize, u32>,
    current: Option<Arc<PlainSnapshot>>,
}

#[derive(Clone)]
pub(crate) struct PlainSnapshot {
    groups: Vec<Arc<Pins>>,
    len: usize,
}

impl PlainSnapshot {
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn contains(&self, key: usize) -> bool {
        self.groups[bucket(key)].contains_key(&key)
    }

    pub(crate) fn ids(&self) -> impl Iterator<Item = &usize> {
        self.groups.iter().flat_map(|group| group.keys())
    }
}


impl PlainCopies {
    pub(super) fn tracks(&self, shadow: &Shadow) -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| super::heap_snapshot_holds_enabled()
            && std::env::var_os("LARP_HEAP_PIN_GROUPS").is_some_and(|v| v == "1"))
            && shadow.only_held() && !shadow.has_uploaded()
    }

    pub(super) fn add(&mut self, shadow: &Arc<Shadow>) -> bool {
        let key = Arc::as_ptr(shadow) as usize;
        let count = self.counts.entry(key).or_default();
        *count += 1;
        if *count != 1 {
            return false;
        }
        let snapshot = self.current.get_or_insert_with(|| Arc::new(PlainSnapshot {
            groups: vec![Arc::new(Pins::default()); BUCKETS], len: 0,
        }));
        let next = Arc::make_mut(snapshot);
        Arc::make_mut(&mut next.groups[bucket(key)]).insert(key, shadow.clone());
        next.len += 1;
        true
    }

    pub(super) fn remove(&mut self, shadow: &Arc<Shadow>) -> bool {
        let key = Arc::as_ptr(shadow) as usize;
        let count = self.counts.get_mut(&key).expect("every picked GPU-only view contributes one hold");
        *count -= 1;
        if *count != 0 {
            return false;
        }
        self.counts.remove(&key);
        let next = Arc::make_mut(self.current.as_mut().unwrap());
        let removed = Arc::make_mut(&mut next.groups[bucket(key)]).remove(&key);
        debug_assert!(removed.is_some());
        next.len -= 1;
        true
    }

    pub(super) fn publish(&self) -> Option<Arc<PlainSnapshot>> {
        let current = self.current.as_ref().filter(|s| s.len != 0)?;
        let _zone = larp_tracy::zone!("draw: publish plain heap pins", "count={}", current.len);
        Some(current.clone())
    }
}
