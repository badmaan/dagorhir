//! NVIDIA wave32 passes applied only to named programs. A self-contained
//! <name>.pass.rs expression returns a Pass. Its sorted <name>.hashes gives
//! one 16-digit program per line. Callbacks must depend only on inputs and
//! shared translator code. Keep helpers local to the expression. Never read
//! another pass, a setting or a file from a callback.
//!
//! The same ordered selection drives lowering and cache identity. Adding a
//! program to one list does not alter any existing program's identity.

use super::{Module, V};
use crate::emit::by_hash::{self, Feed};
use std::sync::OnceLock;

type Fold = fn(&mut Module, u32, &mut bool) -> Option<V>;

type Class = fn(&mut Module, usize, V, V, bool) -> Option<V>;

struct Pass {
    switch: &'static str,
    class: Option<Class>,
    fold: Option<Fold>,
    cleanup: Option<fn(&mut Module) -> bool>,
}

struct Rule {
    name: &'static str,
    hashes: &'static [u64],
    pass: Pass,
    text: &'static str,
    enabled: OnceLock<bool>,
}

include!(concat!(env!("OUT_DIR"), "/scoped.rs"));

fn active(hash: u64) -> impl Iterator<Item = &'static Rule> {
    let nv = crate::emit::host_nvidia() && crate::emit::host_uses_wave32();
    RULES.iter().filter(move |r| {
        nv && *r.enabled.get_or_init(|| std::env::var_os(r.pass.switch).is_some_and(|v| v == "1"))
            && r.hashes.binary_search(&hash).is_ok()
    })
}

pub(in crate::emit) fn feed(hash: u64, f: &mut Feed) -> bool {
    let mut any = false;
    for rule in active(hash) {
        f.u64(0x53434f50);
        f.source(rule.name);
        f.source(rule.text);
        any = true;
    }
    any
}

pub(in crate::emit) fn class(m: &mut Module, block: usize, x: V, mask: V, f16: bool) -> Option<V> {
    active(by_hash::current_hash())
        .filter_map(|r| r.pass.class)
        .find_map(|f| f(m, block, x, mask, f16))
}

// Collect once per walk, outside the instruction loop.
pub(super) fn folds(fold: bool) -> arrayvec::ArrayVec<Fold, { RULES.len() }> {
    let mut folds = arrayvec::ArrayVec::new();
    if fold {
        folds.extend(active(by_hash::current_hash()).filter_map(|r| r.pass.fold));
    }
    folds
}

pub(super) fn cleanups() -> impl Iterator<Item = fn(&mut Module) -> bool> {
    active(by_hash::current_hash()).filter_map(|r| r.pass.cleanup)
}
