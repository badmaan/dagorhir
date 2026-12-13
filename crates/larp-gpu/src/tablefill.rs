//! Descriptor tables as the title describes them: what a table bound by
//! address holds, told where the title makes it.
//!
//! The title's unit is the fill. A flush that needs a table allocates it in
//! the context's transient page, fills it whole in one call
//! (`descriptor_table_fill`, `cctx_descriptor_table_fill_impl`: the table's
//! address and its layout) and binds it in the same call, on the same
//! thread. Nothing writes the table after the fill, and a table bound again
//! with no fill is the same table: the title forgets its cached tables at
//! every list begin and kick.
//! The front end detours both fill functions; after the
//! title's own fill each leaves a note for its thread ([`filled`]), which
//! the bind call of that very address takes ([`noted`]).
//!
//! The persistent tables of the title's global blocks are bound by address
//! with no fill before the bind. Each is a table object made once at the
//! title's init with its address and its layout (the same layout type), and
//! the objects stand in one array of the title's, read here once the title
//! has made them ([`persistent`]). Their entries are written only through
//! the device's `CopyDescriptorsSimple` (`crate::descriptor::copy_simple`),
//! which tells each write here ([`written`]): a table's count of writes is
//! what a list built from it stands under.
//!
//! A bind call's address is so described in one of two ways or not at all
//! ([`Described`]); the lists made from a description are `crate::draw`'s
//! (`State::table_lists`), which drops a draw that reads a table nothing
//! described: there is no derivation from title memory to fall back on.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::hash::BuildHasherDefault;
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Parses `LARP_XG_TABLEFILL_P3_OPT`: default ON (`1`), set `0` for A/B comparison.
fn parse_p3_opt_env(val: Option<&OsStr>) -> bool {
    val.is_none_or(|v| v != "0")
}

/// Whether Round 3 XG / tablefill / indirect optimizations are enabled
/// (`LARP_XG_TABLEFILL_P3_OPT`, default ON).
#[inline]
pub(crate) fn p3_opt_enabled() -> bool {
    // 0: uninitialized, 1: off, 2: on.
    static ENABLED: AtomicU8 = AtomicU8::new(0);
    match ENABLED.load(Relaxed) {
        1 => false,
        2 => true,
        _ => p3_opt_init(&ENABLED),
    }
}

#[cold]
#[inline(never)]
fn p3_opt_init(state: &AtomicU8) -> bool {
    let on = parse_p3_opt_env(std::env::var_os("LARP_XG_TABLEFILL_P3_OPT").as_deref());
    state.store(if on { 2 } else { 1 }, Relaxed);
    on
}

/// Parses `LARP_ETW_DESC_OPT`: default ON (`1`), set `0` for A/B comparison.
fn parse_etw_desc_opt_env(val: Option<&OsStr>) -> bool {
    val.is_none_or(|v| v != "0")
}

/// Whether the ETW descriptor / `structure_view_at` /
/// `create_placed_srv` / `heapfeed::written` hot-path optimizations are enabled
/// (`LARP_ETW_DESC_OPT`, default ON).
#[inline]
pub(crate) fn etw_desc_opt_enabled() -> bool {
    // 0: uninitialized, 1: off, 2: on.
    static ENABLED: AtomicU8 = AtomicU8::new(0);
    match ENABLED.load(Relaxed) {
        1 => false,
        2 => true,
        _ => etw_desc_opt_init(&ENABLED),
    }
}

#[cold]
#[inline(never)]
fn etw_desc_opt_init(state: &AtomicU8) -> bool {
    let on = parse_etw_desc_opt_env(std::env::var_os("LARP_ETW_DESC_OPT").as_deref());
    state.store(if on { 2 } else { 1 }, Relaxed);
    on
}

/// What describes a table bound by address.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Described {
    /// Nothing: not the table of the thread's last fill, not a persistent
    /// table.
    #[default]
    None,
    /// The table of a fill, with the layout the fill was given (title data,
    /// `desc_table_layout`).
    Transient(u64),
    /// Persistent table `i` of the title's array.
    Persistent(u32),
}

/// An entry's class in a layout: its run of words (shader resource views,
/// unordered access views, constant buffer views), in the order the title
/// lays them out. An entry of [`entries`] is its index in the table with
/// the class at [`CLASS_SHIFT`].
pub(crate) const SRV: u32 = 0;
pub(crate) const UAV: u32 = 1;
pub(crate) const CBV: u32 = 2;
pub(crate) const CLASS_SHIFT: u32 = 16;
/// The entry's index in the table.
pub(crate) const INDEX: u32 = 0xFFFF;

/// Gather CPU-side table counts without adding GPU timestamp queries.
fn report_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("LARP_TABLE_COUNTS").is_some_and(|v| v == "1"))
}

/// 2-way set-associative TLS cache geometry for decoded `desc_table_layout`
/// entries (512 sets x 2 ways = 1024 entries when `LARP_DESC_LOW01_OPT=1`;
/// way 0 only = 512 direct-mapped entries when disabled).
const LAYOUT_CACHE_BITS: usize = 9;
const LAYOUT_CACHE_SETS: usize = 1 << LAYOUT_CACHE_BITS;
const LAYOUT_CACHE_WAYS: usize = 2;
/// Inline entry capacity stored directly inside [`CachedLayout`] to eliminate
/// heap allocation and secondary pointer chases on typical shader tables.
const LAYOUT_CACHE_INLINE_CAP: usize = 24;

struct CachedLayout {
    layout: u64,
    header: u64,
    first_word: u32,
    count: u32,
    len: u16,
    non_cbv_len: u16,
    persistent: bool,
    inline: [u32; LAYOUT_CACHE_INLINE_CAP],
    overflow: Vec<u32>,
}

impl Default for CachedLayout {
    fn default() -> Self {
        Self {
            layout: 0,
            header: 0,
            first_word: 0,
            count: 0,
            len: 0,
            non_cbv_len: 0,
            persistent: false,
            inline: [0u32; LAYOUT_CACHE_INLINE_CAP],
            overflow: Vec::new(),
        }
    }
}

impl CachedLayout {
    #[inline]
    fn entries_slice(&self) -> &[u32] {
        if self.overflow.is_empty() {
            &self.inline[..self.len as usize]
        } else {
            &self.overflow
        }
    }
}

#[derive(Default)]
struct CacheSet {
    mru: u8,
    ways: [CachedLayout; LAYOUT_CACHE_WAYS],
}

#[inline]
fn layout_slot(layout: u64, persistent: bool) -> usize {
    let key = layout.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (u64::from(persistent) << 56);
    ((key >> (64 - LAYOUT_CACHE_BITS)) as usize) & (LAYOUT_CACHE_SETS - 1)
}

thread_local! {
    /// The thread's last fill no bind has taken: the table's address and
    /// its layout (0: none).
    static NOTE: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
    /// Lock-free per-thread 2-way set-associative cache of decoded layout entries.
    static LAYOUT_CACHE: RefCell<Vec<CacheSet>> = const { RefCell::new(Vec::new()) };
    #[cfg(test)]
    static LAYOUT_CACHE_HITS: Cell<u64> = const { Cell::new(0) };
}

#[cold]
#[inline(never)]
fn note_odd_layout(layout: u64) {
    add(N::OddLayouts, 1);
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        tracing::warn!(
            layout = format_args!("{layout:#x}"),
            "descriptor tables: a transient table's layout has bytes +10 or +12 set, which its fill does not read \
             (said once; counted)"
        )
    });
}

#[cold]
#[inline(never)]
fn note_oob_entry(layout: u64, k: u32, count: u32) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        tracing::warn!(
            layout = format_args!("{layout:#x}"),
            k,
            count,
            "descriptor tables: a layout names an entry past the table's size; left out (said once)"
        )
    });
}

/// The title has filled the table at `table` (its CPU address, which is the
/// address its bind passes: the layer's heaps have one address for the CPU
/// and the GPU) whole, as `layout` lays it out. Called by the front end's
/// detour of each fill function after the function returned, on the thread
/// that filled; a fill with no bind after it (a table of no slots on a
/// compute flush) leaves a note the next fill replaces.
///
/// The transient fill reads the shader resource views' words by the count
/// at +11 and the unordered access views' by +13; the persistent tables'
/// writer adds +10 and +12 to those runs. A transient layout with either
/// set would be read in the wrong words by the title's own fill: counted,
/// and the first said.
pub fn filled(table: u64, layout: u64) {
    add(N::Fills, 1);
    if layout != 0 {
        let odd = if p3_opt_enabled() {
            // SAFETY: the layout the title's fill has just read, title data (+8..+16 is valid).
            (unsafe { ((layout + 10) as *const u32).read_unaligned() } & 0x00FF_00FF) != 0
        } else {
            // SAFETY: the layout the title's fill has just read, title data.
            let [a, b] = unsafe { [((layout + 10) as *const u8).read(), ((layout + 12) as *const u8).read()] };
            (a | b) != 0
        };
        if odd {
            note_odd_layout(layout);
        }
    }
    NOTE.set((table, layout));
}

/// The layout of the calling thread's last fill, if it filled the table at
/// `table`, which the thread binds now: the note is taken. A table with a
/// note is a table just filled, whatever was bound at its address before.
#[inline]
pub(crate) fn noted(table: u64) -> Option<u64> {
    let (at, layout) = NOTE.get();
    (at == table && layout != 0).then(|| {
        NOTE.set((0, 0));
        layout
    })
}

/// What describes `table`, bound with no fill of the calling thread's
/// before it: the persistent table at that address, else nothing.
#[inline]
pub(crate) fn unfilled(table: u64) -> Described {
    persistent().and_then(|p| p.at(table)).map_or(Described::None, Described::Persistent)
}

/// Decodes `runs` from `layout + 24` into `slot` (using inline storage when
/// `p3_opt && total <= LAYOUT_CACHE_INLINE_CAP` to avoid heap allocation).
///
/// # Safety
/// `layout + 24` must be readable for `total` `u32` words.
#[cold]
#[inline(never)]
unsafe fn decode_into_slot(
    slot: &mut CachedLayout,
    layout: u64,
    persistent: bool,
    header: u64,
    first_word: u32,
    count: u32,
    runs: [(u32, u32); 3],
    total: usize,
    use_inline: bool,
) {
    let mut written = 0usize;
    let mut non_cbv_written = 0usize;
    let mut src = (layout + 24) as *const u32;
    if use_inline && total <= LAYOUT_CACHE_INLINE_CAP {
        slot.overflow.clear();
        let dst = slot.inline.as_mut_ptr();
        for (class_bits, n) in runs {
            let is_non_cbv = class_bits != (CBV << CLASS_SHIFT);
            for _ in 0..n {
                // SAFETY: caller guarantees `total` words at `layout + 24`.
                let word = unsafe { src.read_unaligned() };
                // SAFETY: advancing within the layout's `total` words.
                src = unsafe { src.add(1) };
                let k = (word >> 16) & 0x3FF;
                if k >= count {
                    note_oob_entry(layout, k, count);
                    continue;
                }
                // SAFETY: `written < total <= LAYOUT_CACHE_INLINE_CAP`.
                unsafe { dst.add(written).write(k | class_bits) };
                written += 1;
                non_cbv_written += usize::from(is_non_cbv);
            }
        }
        slot.len = written as u16;
    } else {
        slot.overflow.clear();
        slot.overflow.reserve(total);
        // SAFETY: `slot.overflow.reserve(total)` guarantees room for at least `total` elements.
        let dst = slot.overflow.as_mut_ptr();
        for (class_bits, n) in runs {
            let is_non_cbv = class_bits != (CBV << CLASS_SHIFT);
            for _ in 0..n {
                // SAFETY: caller guarantees `total` words at `layout + 24`.
                let word = unsafe { src.read_unaligned() };
                // SAFETY: advancing within the layout's `total` words.
                src = unsafe { src.add(1) };
                let k = (word >> 16) & 0x3FF;
                if k >= count {
                    note_oob_entry(layout, k, count);
                    continue;
                }
                // SAFETY: `written < total <= slot.overflow.capacity()`.
                unsafe { dst.add(written).write(k | class_bits) };
                written += 1;
                non_cbv_written += usize::from(is_non_cbv);
            }
        }
        // SAFETY: `written` elements have been initialized.
        unsafe { slot.overflow.set_len(written) };
        slot.len = 0;
    }
    slot.non_cbv_len = non_cbv_written as u16;
    slot.layout = layout;
    slot.persistent = persistent;
    slot.header = header;
    slot.first_word = first_word;
    slot.count = count;
}

#[cold]
#[inline(never)]
fn init_layout_cache(cache: &mut Vec<CacheSet>) {
    cache.resize_with(LAYOUT_CACHE_SETS, CacheSet::default);
}

#[cold]
#[inline(never)]
unsafe fn entries_miss(
    layout: u64,
    persistent: bool,
    header: u64,
    set_idx: usize,
    p3_opt: bool,
    two_way: bool,
    out: &mut Vec<u32>,
) -> Option<(u32, usize)> {
    let count = (header & 0xFFFF) as u32;
    let b10 = ((header >> 16) & 0xFF) as u32;
    let b11 = ((header >> 24) & 0xFF) as u32;
    let b12 = ((header >> 32) & 0xFF) as u32;
    let b13 = ((header >> 40) & 0xFF) as u32;
    let b15 = ((header >> 56) & 0xFF) as u32;
    // The runs as the title's code that fills such a table reads them.
    let runs = if persistent {
        [(SRV << CLASS_SHIFT, b10 + b11), (UAV << CLASS_SHIFT, b12 + b13), (CBV << CLASS_SHIFT, b15)]
    } else {
        [(SRV << CLASS_SHIFT, b11), (UAV << CLASS_SHIFT, b13), (CBV << CLASS_SHIFT, b15)]
    };
    let total = (runs[0].1 + runs[1].1 + runs[2].1) as usize;
    if total == 0 {
        return Some((count, 0));
    }
    // SAFETY: `total > 0`, so at least one entry word exists at `layout + 24`.
    // Validating `(header, first_word)` alongside `(layout, persistent)` keeps
    // the TLS cache sound even if a layout address were ever reused.
    let first_word = unsafe { ((layout + 24) as *const u32).read_unaligned() };
    let non_cbv_len = LAYOUT_CACHE.with_borrow_mut(|cache| {
        if cache.is_empty() {
            init_layout_cache(cache);
        }
        let set = &mut cache[set_idx];
        let mru = if two_way { (set.mru & 1) as usize } else { 0 };
        if !p3_opt {
            let matches = |slot: &CachedLayout| {
                slot.layout == layout
                    && slot.persistent == persistent
                    && slot.header == header
                    && slot.first_word == first_word
            };
            if matches(&set.ways[mru]) {
                #[cfg(test)]
                LAYOUT_CACHE_HITS.with(|h| h.set(h.get() + 1));
                out.extend_from_slice(set.ways[mru].entries_slice());
                return usize::from(set.ways[mru].non_cbv_len);
            }
            if two_way {
                let other = mru ^ 1;
                if matches(&set.ways[other]) {
                    #[cfg(test)]
                    LAYOUT_CACHE_HITS.with(|h| h.set(h.get() + 1));
                    set.mru = other as u8;
                    out.extend_from_slice(set.ways[other].entries_slice());
                    return usize::from(set.ways[other].non_cbv_len);
                }
            }
        }
        // Evict LRU way (or way 0 when `LARP_DESC_LOW01_OPT=0`), overwriting
        // `mru` in-place if the same layout mutated to avoid evicting a healthy neighbor.
        let target_way = if !two_way {
            0
        } else if set.ways[mru].layout == layout && set.ways[mru].persistent == persistent {
            mru
        } else {
            mru ^ 1
        };
        let slot = &mut set.ways[target_way];
        // SAFETY: `total > 0` words exist at `layout + 24`.
        unsafe {
            decode_into_slot(
                slot,
                layout,
                persistent,
                header,
                first_word,
                count,
                runs,
                total,
                p3_opt,
            );
        }
        out.extend_from_slice(slot.entries_slice());
        let non_cbv = usize::from(slot.non_cbv_len);
        set.mru = target_way as u8;
        non_cbv
    });
    Some((count, non_cbv_len))
}

/// The size in slots of the table `described` describes, together with the
/// count of leading non-CBV (`SRV` + `UAV`) entries appended into `out`.
/// Because layouts always emit runs in `[SRV, UAV, CBV]` order, the appended
/// entries partition cleanly into `[0..non_cbv_len]` (non-CBV) and
/// `[non_cbv_len..]` (CBV).
pub(crate) fn entries_split(described: Described, out: &mut Vec<u32>) -> Option<(u32, usize)> {
    let (layout, persistent) = match described {
        Described::None => return None,
        Described::Transient(layout) => (layout, false),
        Described::Persistent(i) => (*persistent()?.layouts.get(i as usize)?, true),
    };
    if layout == 0 {
        return None;
    }
    // SAFETY: a layout the title's fill or table object names, title data
    // that lives as long as the program or the object using it. Bytes +8..+16
    // hold the u16 slot count at +8 and run-count bytes at +10, +11, +12,
    // +13, +15.
    let header = unsafe { ((layout + 8) as *const u64).read_unaligned() };
    let p3_opt = p3_opt_enabled();
    let two_way = true;
    let set_idx = layout_slot(layout, persistent);

    if p3_opt {
        let mut hit: Option<(u32, usize)> = None;
        LAYOUT_CACHE.with_borrow_mut(|cache| {
            if cache.is_empty() {
                init_layout_cache(cache);
            }
            let set = &mut cache[set_idx];
            let mru = if two_way { (set.mru & 1) as usize } else { 0 };
            let header_matches = |w: &CachedLayout| {
                w.layout == layout && w.persistent == persistent && w.header == header
            };
            // Because cached slots are only populated when `total > 0`, a header
            // match guarantees `layout + 24` is readable without unpacking `b10..b15`.
            if header_matches(&set.ways[mru]) {
                // SAFETY: `total > 0` is implied by matching `(layout, persistent, header)`.
                let first_word = unsafe { ((layout + 24) as *const u32).read_unaligned() };
                if set.ways[mru].first_word == first_word {
                    #[cfg(test)]
                    LAYOUT_CACHE_HITS.with(|h| h.set(h.get() + 1));
                    out.extend_from_slice(set.ways[mru].entries_slice());
                    hit = Some((set.ways[mru].count, usize::from(set.ways[mru].non_cbv_len)));
                    return;
                }
            } else if two_way {
                let other = mru ^ 1;
                if header_matches(&set.ways[other]) {
                    // SAFETY: `total > 0` is implied by matching `(layout, persistent, header)`.
                    let first_word = unsafe { ((layout + 24) as *const u32).read_unaligned() };
                    if set.ways[other].first_word == first_word {
                        #[cfg(test)]
                        LAYOUT_CACHE_HITS.with(|h| h.set(h.get() + 1));
                        set.mru = other as u8;
                        out.extend_from_slice(set.ways[other].entries_slice());
                        hit = Some((set.ways[other].count, usize::from(set.ways[other].non_cbv_len)));
                        return;
                    }
                }
            }
        });
        if let Some(res) = hit {
            return Some(res);
        }
    }

    // SAFETY: `layout` is a valid title `desc_table_layout` pointer whose
    // header was just read above.
    unsafe { entries_miss(layout, persistent, header, set_idx, p3_opt, two_way, out) }
}

/// The size in slots of the table `described` describes, with its entries
/// put into `out` (each its index in the table, its class at
/// [`CLASS_SHIFT`]), read from its layout now. None for no description or
/// no layout. An entry at or past the table's size is left out (said once).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn entries(described: Described, out: &mut Vec<u32>) -> Option<u32> {
    entries_split(described, out).map(|(count, _)| count)
}

/// The front end's place of the title's array of persistent table objects
/// ([`persistent_tables`]): the array's address, its count, the address of
/// the byte that says they are made, and in an object the offsets of the
/// layout pointer and of the table's address.
static OBJECTS: [AtomicUsize; 5] = [const { AtomicUsize::new(0) }; 5];

/// Where the title keeps its persistent tables: `count` pointers from
/// `array` to table objects, each with its layout pointer at `layout_at`
/// (the low two bits the table's root index) and its table's address at
/// `table_at`; an object is null for a block that has no layout. The title
/// makes them all in one call at its init and then sets the byte at `made`:
/// the array is read once that byte is set. Called by the front end before
/// the title runs.
pub fn persistent_tables(array: usize, count: usize, made: usize, layout_at: usize, table_at: usize) {
    for (slot, value) in OBJECTS.iter().zip([array, count, made, layout_at, table_at]) {
        slot.store(value, Relaxed);
    }
}

/// One persistent table.
struct Table {
    start: u64,
    end: u64,
    index: u32,
}

/// The persistent tables, by address, and by its index in the title's
/// array each one's layout (0: no table there) and count of writes.
struct Persistent {
    tables: Vec<Table>,
    by_start: HashMap<u64, u32, BuildHasherDefault<crate::descriptor::stage::KeyHasher>>,
    /// Compact power-of-2 open-addressed lookup table `(start, index)` with
    /// `0` as empty sentinel (`start == 0` is never inserted).
    by_start_flat: Box<[(u64, u32)]>,
    flat_shift: u32,
    layouts: Box<[u64]>,
    writes: Box<[AtomicU64]>,
    /// The first table's start and the last one's end.
    low: u64,
    high: u64,
}

impl Persistent {
    fn build_flat(tables: &[Table]) -> (Box<[(u64, u32)]>, u32) {
        let cap = tables.len().saturating_mul(2).next_power_of_two().max(16);
        let shift = 64 - cap.trailing_zeros();
        let mask = cap - 1;
        let mut flat = vec![(0u64, 0u32); cap].into_boxed_slice();
        for t in tables {
            if t.start == 0 {
                continue;
            }
            let mut idx = (t.start.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> shift) as usize;
            while flat[idx].0 != 0 && flat[idx].0 != t.start {
                idx = (idx + 1) & mask;
            }
            flat[idx] = (t.start, t.index);
        }
        (flat, shift)
    }

    #[inline]
    fn at_flat(&self, table: u64) -> Option<u32> {
        if table == 0 {
            return None;
        }
        let mask = self.by_start_flat.len() - 1;
        let mut idx = (table.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> self.flat_shift) as usize;
        loop {
            // SAFETY: `idx <= mask == self.by_start_flat.len() - 1`.
            let (k, v) = unsafe { *self.by_start_flat.get_unchecked(idx) };
            if k == table {
                return Some(v);
            }
            if k == 0 {
                return None;
            }
            idx = (idx + 1) & mask;
        }
    }

    /// The index of the table that begins at `table`.
    #[inline]
    fn at(&self, table: u64) -> Option<u32> {
        if table < self.low || table >= self.high {
            return None;
        }
        if p3_opt_enabled() {
            return self.at_flat(table);
        }
        self.by_start.get(&table).copied()
    }
}

static PERSISTENT: OnceLock<Persistent> = OnceLock::new();

/// The persistent tables, read from the title's array once the title has
/// made its objects; none before (or without the front end's place of it).
#[inline]
fn persistent() -> Option<&'static Persistent> {
    if let Some(p) = PERSISTENT.get() {
        return Some(p);
    }
    persistent_init()
}

#[cold]
#[inline(never)]
fn persistent_init() -> Option<&'static Persistent> {
    let [array, count, made, layout_at, table_at] = OBJECTS.each_ref().map(|a| a.load(Relaxed));
    // SAFETY: a byte of the title's image, which the front end placed.
    if array == 0 || count == 0 || made == 0 || unsafe { (made as *const u8).read_volatile() } == 0 {
        return None;
    }
    let mut tables = Vec::with_capacity(count);
    let mut layouts = vec![0u64; count].into_boxed_slice();
    for i in 0..count {
        // SAFETY: the title's array of `count` pointers, in its image.
        let object = unsafe { ((array + 8 * i) as *const usize).read_volatile() };
        if object == 0 {
            continue;
        }
        // SAFETY: a table object the title made, which lives until its
        // shutdown.
        let (layout, start) = unsafe {
            (((object + layout_at) as *const u64).read() & !3, ((object + table_at) as *const u64).read())
        };
        if layout == 0 || start == 0 {
            continue;
        }
        // SAFETY: the object's layout, title data.
        let slots = u64::from(unsafe { ((layout + 8) as *const u16).read_unaligned() });
        layouts[i] = layout;
        tables.push(Table { start, end: start + 32 * slots, index: i as u32 });
    }
    tables.sort_by_key(|t| t.start);
    let mut by_start = HashMap::with_capacity_and_hasher(tables.len(), BuildHasherDefault::default());
    for t in &tables {
        by_start.insert(t.start, t.index);
    }
    let (by_start_flat, flat_shift) = Persistent::build_flat(&tables);
    let (low, high) = (tables.first().map_or(0, |t| t.start), tables.iter().map(|t| t.end).max().unwrap_or(0));
    let writes = (0..count).map(|_| AtomicU64::new(0)).collect();
    let p = PERSISTENT.get_or_init(|| Persistent {
        tables,
        by_start,
        by_start_flat,
        flat_shift,
        layouts,
        writes,
        low,
        high,
    });
    tracing::debug!(
        tables = p.tables.len(),
        "descriptor tables: the persistent ones read from the title's table objects, {:#x} to {:#x}",
        p.low,
        p.high
    );
    Some(p)
}

/// The count of writes into persistent table `i` so far.
#[inline]
pub(crate) fn writes(i: u32) -> u64 {
    PERSISTENT.get().and_then(|p| p.writes.get(i as usize)).map_or(0, |w| w.load(Relaxed))
}

/// Whether `[dst, dst + len)` may overlap any persistent descriptor table that
/// recording threads could concurrently read via `descriptor::read_record`.
#[inline]
#[allow(dead_code)]
pub(crate) fn maybe_persistent(dst: u64, len: u64) -> bool {
    if let Some(p) = PERSISTENT.get() {
        let end = dst.saturating_add(len);
        end > p.low && dst < p.high
    } else {
        OBJECTS[0].load(Relaxed) != 0
    }
}

/// The device wrote the view descriptors `[dst, dst + len)` (bytes): each
/// persistent table it meets has its count of writes moved.
#[inline]
pub(crate) fn written(dst: u64, len: u64) {
    let Some(p) = PERSISTENT.get() else {
        return;
    };
    let end = dst.saturating_add(len);
    if end <= p.low || dst >= p.high {
        return;
    }
    written_slow(p, dst, end);
}

#[cold]
#[inline(never)]
fn written_slow(p: &Persistent, dst: u64, end: u64) {
    // Tables are disjoint: from the last that begins at or before `dst`.
    let from = p.tables.partition_point(|t| t.start <= dst).saturating_sub(1);
    for t in p.tables[from..].iter().take_while(|t| t.start < end) {
        if t.end > dst {
            p.writes[t.index as usize].fetch_add(1, Relaxed);
        }
    }
}

/// What is counted of tables' lists, since the start.
#[derive(Clone, Copy)]
#[repr(usize)]
pub(crate) enum N {
    /// Fills noted ([`filled`]).
    Fills,
    /// Lists built, of transient and of persistent tables, and the entries
    /// in them.
    BuiltTransient,
    BuiltPersistent,
    Entries,
    /// Of those entries, the ones named by their bytes' place in the heap
    /// view (`crate::draw`'s `bytes_word`); and the views made of such
    /// bytes at a bind, for a stage whose program takes the entry's word as
    /// a slot alone, and those of them for a program that takes every entry
    /// of the table so (a replacement shader, a table reached at a place
    /// the code computes).
    Bytes,
    ByteViews,
    ByteViewsEvery,
    /// Binds that found their table's list standing with nothing owed by
    /// the entries their stage reads, and of them those with no entry of
    /// the list owed (no entry read).
    Found,
    Skipped,
    /// Binds that made entries their stage reads readable, and those
    /// entries.
    Worked,
    WorkedEntries,
    /// Standing lists whose entries were taken again (a record's staged
    /// slot may have moved), whose entries' work became owed again (the
    /// host list's bits of buffer views or of texture views emptied), and
    /// whose entries of buffer objects' copies' work did (a write lock on
    /// an object opened).
    Retaken,
    Emptied,
    Opened,
    /// Lists copied forward into the scratch chunk a bind reads.
    Copied,
    /// Transient lists built from the list of the fill before at their
    /// root slot (`crate::draw`'s `State::stand`): those lists, the entries
    /// they carried from it, and the lists that kept its place (no word
    /// changed).
    Carries,
    Carried,
    CarriesInPlace,
    /// Entries of lists built anew taken from the list memo
    /// (`crate::draw`'s `ListMemo`: the same record built earlier in the
    /// same list under the same counts), not walked again.
    MemoHits,
    /// Diagnostics builds' check: carried entries
    /// whose word was found again as a build finds it, and those found
    /// another.
    #[cfg(feature = "diagnostics")]
    CarryCompared,
    #[cfg(feature = "diagnostics")]
    CarryDifferent,
    /// Of the carried words a build finds another for, not counted
    /// different: a slot of a set of views of per-frame memory that ended
    /// (the list's word shows the same view until the list ends).
    #[cfg(feature = "diagnostics")]
    CarrySetEnded,
    /// Root arguments at a bind (`crate::draw`'s `Sent`): tables, views and
    /// blocks of constants sent to the host list, and those not sent as the
    /// list had them.
    RootTables,
    RootTablesSame,
    RootViews,
    RootViewsSame,
    RootConstants,
    RootConstantsSame,
    /// Draws and dispatches dropped for a table nothing described.
    Dropped,
    /// Fills whose layout has +10 or +12 set.
    OddLayouts,
}

const COUNTS: usize = N::OddLayouts as usize + 1;

static TOTAL: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

/// A thread's counts not yet in [`TOTAL`], and how many were added since
/// they last went there.
struct Local {
    counts: [Cell<u64>; COUNTS],
    adds: Cell<u32>,
}

thread_local! {
    static LOCAL: Local = const { Local { counts: [const { Cell::new(0) }; COUNTS], adds: Cell::new(0) } };
}

/// A thread's counts go to the total after this many additions.
const TOGETHER: u32 = 4096;

/// Counts `by` of `n`. The recording threads count at every bind of every
/// table, so each counts for itself and adds to the total [`TOGETHER`] at a
/// time (a report is short of what its threads still hold: under that many
/// additions each); and only where a report is printed (a diagnostics
/// build, or with the card's time). What is rare and says a premise is
/// wrong is counted at once, always.
#[inline]
pub(crate) fn add(n: N, by: u64) {
    if matches!(n, N::Dropped | N::OddLayouts) {
        TOTAL[n as usize].fetch_add(by, Relaxed);
        return;
    }
    if !(cfg!(feature = "diagnostics") || crate::cardzones::times() || report_enabled()) {
        return;
    }
    add_local_slow(n, by);
}

#[cold]
#[inline(never)]
fn add_local_slow(n: N, by: u64) {
    LOCAL.with(|l| {
        let c = &l.counts[n as usize];
        c.set(c.get() + by);
        l.adds.set(l.adds.get() + 1);
        if l.adds.get() == TOGETHER {
            l.adds.set(0);
            for (total, mine) in TOTAL.iter().zip(&l.counts) {
                match mine.replace(0) {
                    0 => {}
                    v => {
                        total.fetch_add(v, Relaxed);
                    }
                }
            }
        }
    });
}

/// The counts since the last call with `seen`, per frame.
fn since(seen: &Mutex<[u64; COUNTS]>, frames: f64) -> [f64; COUNTS] {
    let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
    std::array::from_fn(|i| {
        let now = TOTAL[i].load(Relaxed);
        let n = now.wrapping_sub(seen[i]);
        seen[i] = now;
        n as f64 / frames
    })
}

/// The counts as a report's text.
fn text(v: &[f64; COUNTS]) -> String {
    let at = |n: N| v[n as usize];
    format!(
        "{:.0} fills noted; lists built {:.0} of transient tables, {:.0} of persistent ones ({:.0} entries, {:.0} of \
         them views named by their bytes' place in the heap view; {:.1} views made of such bytes for a stage whose program \
         takes the entry as a slot alone, {:.1} of them for a program that takes every entry of the table so); binds of a standing list: {:.0} with nothing owed by the entries their stage reads ({:.0} of them with no entry of the \
         list owed: none read), {:.0} that made {:.0} entries readable; {:.0} standing lists taken again (a staged slot \
         may have moved), {:.0} with their entries' work owed again (bits emptied), {:.0} with their buffer objects' \
         entries' work owed again (a write lock on an object opened); {:.1} lists copied forward into a bind's scratch \
         chunk; {:.1} draws or dispatches dropped for a table nothing described; {:.1} fills whose layout has +10 or +12 \
         set; {:.0} transient lists built from the list of the fill before at their root slot, {:.0} entries carried \
         from it, {:.0} of those lists in its place (no word changed); {:.0} entries taken from the list memo; root arguments at a bind, sent and not sent as the host list had them: tables {:.0} and {:.0}, views {:.0} and \
         {:.0}, blocks of constants {:.0} and {:.0}{}",
        at(N::Fills),
        at(N::BuiltTransient),
        at(N::BuiltPersistent),
        at(N::Entries),
        at(N::Bytes),
        at(N::ByteViews),
        at(N::ByteViewsEvery),
        at(N::Found),
        at(N::Skipped),
        at(N::Worked),
        at(N::WorkedEntries),
        at(N::Retaken),
        at(N::Emptied),
        at(N::Opened),
        at(N::Copied),
        at(N::Dropped),
        at(N::OddLayouts),
        at(N::Carries),
        at(N::Carried),
        at(N::CarriesInPlace),
        at(N::MemoHits),
        at(N::RootTables),
        at(N::RootTablesSame),
        at(N::RootViews),
        at(N::RootViewsSame),
        at(N::RootConstants),
        at(N::RootConstantsSame),
        carry_check_text(v),
    )
}

/// The check's counts, for [`text`].
fn carry_check_text(_v: &[f64; COUNTS]) -> String {
    #[cfg(feature = "diagnostics")]
    return format!(
        "; check: {:.0} carried words compared with the word a build finds, {:.3} different, {:.3} more a slot of \
         an ended set of views of per-frame memory",
        _v[N::CarryCompared as usize],
        _v[N::CarryDifferent as usize],
        _v[N::CarrySetEnded as usize],
    );
    #[cfg(not(feature = "diagnostics"))]
    String::new()
}

/// The diagnostics report's line (`crate::descriptor::host::drawstat`).
#[cfg(feature = "diagnostics")]
pub(crate) fn line(frames: f64) {
    static SEEN: Mutex<[u64; COUNTS]> = Mutex::new([0; COUNTS]);
    tracing::debug!("  descriptor tables from the title's fills per frame: {}", text(&since(&SEEN, frames)));
}

/// CPU-side report when timing queries are disabled.
pub(crate) fn report_without_card(frames: f64) {
    if report_enabled() && !crate::cardzones::times() && frames > 0.0 {
        report(frames);
    }
}

/// Behind the report of the card's time (`LARP_CARD_TIMES`): the counts
/// since the last report, `frames` being the frames of that time.
pub(crate) fn report(frames: f64) {
    static SEEN: Mutex<[u64; COUNTS]> = Mutex::new([0; COUNTS]);
    tracing::info!(
        "descriptor tables from the title's fills, per frame over {frames:.0} frames: {}",
        text(&since(&SEEN, frames))
    );
}
