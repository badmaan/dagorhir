//! The card's memory as one budget for the whole layer: what the system
//! allows, what the layer aims to stay under, and what each pool may be
//! asked to give up for it.
//!
//! The system accounts a budget of the card's own memory to the process and
//! does not refuse what goes past it: it moves the excess to the PC's
//! memory, the card then reads it from there, and frames take seconds until
//! the device is removed (two release runs on a card with a budget of
//! 7.1 GB, as a Series S: 11.8 and 13.6 GB in use at the removal). Nothing
//! of the title's sizes itself by the host's card (its budgets are constants
//! by console), so the bound is the layer's to keep. `crate::hostmem` is
//! the account of what each pool holds; this module is what is done with it.
//!
//! **The figures.** The system's budget and use ([`figures`]) are asked once
//! a frame and held: every reader in a frame goes by the same figures, and
//! a copy made on a title thread costs no call into the system. The launch
//! may name a lower budget (`larp run --card-budget`, [`ask`]): for a
//! card other programs share, and for a run on a large card that is to
//! behave as a small one.
//!
//! **The target** is the budget less a margin ([`Figures::target`]): the
//! system's budget moves by hundreds of MB while a title runs, and what no
//! pool names (the runtime's and the driver's own) grows with it. The layer
//! aims to keep the use at or under the target.
//!
//! **The classes.** A pool is of one class ([`Class`]), which says what is
//! done with it when the use nears the target, in this order:
//! - a cache is dropped (the kept mip textures, `crate::mips` `Store::trim`;
//!   free space of the layer's heaps);
//! - what can be placed in the PC's memory instead is placed there
//!   ([`may_place`], asked when a copy is made);
//! - the title's own demand is left to the title, which bounds it by its
//!   stream budget: that budget stepped down while the world ran had the
//!   title retry refused loads tens of thousands of times a frame and shed
//!   slowly, so nothing here moves it; the player can ask for coarser
//!   streamed textures (the texture detail, [`ask_texture_drop`]), which the
//!   title then streams by its own level choice;
//! - the rest is required and is never refused.
//!
//! What was given up is counted in every build and said with the account's
//! line ([`line`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, Ordering::Relaxed, fence};
use std::time::{Duration, Instant};

use crate::hostmem::Pool;

/// What may be done with a pool's memory when the use nears the target
/// (module comment), in the order it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Class {
    /// Held to save work, made again from what the title or the layer still
    /// has: dropped first.
    Cache = 0,
    /// On the card for speed, with a variant in the PC's memory.
    Placeable,
    /// What the title streams, bounded by its own stream budget.
    TitleDemand,
    /// What the title's frame cannot do without.
    Required,
}

/// Every class, in [`Class`]'s order, with its name in the line.
pub(crate) const CLASSES: [(Class, &str); 4] = [
    (Class::Cache, "cache"),
    (Class::Placeable, "placeable"),
    (Class::TitleDemand, "the title's streaming"),
    (Class::Required, "required"),
];

/// The class of `pool`'s memory on the card. The streamed textures are two
/// classes in one pool: the kept ones are a cache, counted apart by the
/// caller (`crate::mips::kept_bytes`).
pub(crate) fn class(pool: Pool) -> Class {
    match pool {
        Pool::Streamed | Pool::Geometry => Class::TitleDemand,
        Pool::Copies | Pool::Bind => Class::Placeable,
        Pool::Textures
        | Pool::FedHeap
        | Pool::RayTracing
        | Pool::FrameGen
        | Pool::Sharpen
        | Pool::Upload
        | Pool::ReadBack
        | Pool::Diagnostics
        | Pool::AliasPool => Class::Required,
    }
}

/// The budget the launch asked for, in bytes; 0: the system's.
static ASKED: AtomicU64 = AtomicU64::new(0);

/// The launch names a budget of the card's memory (`larp run
/// --card-budget`), in bytes: it takes the place of the system's where it
/// is lower. Call before the title runs.
pub fn ask(budget: Option<u64>) {
    ASKED.store(budget.unwrap_or(0), Relaxed);
    if let Some(b) = budget {
        tracing::info!("card memory: budget {} MB (--card-budget); the lower of it and the system's holds", b >> 20);
    }
}

/// The card's memory as the layer goes by it, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Figures {
    /// The budget: the system's, or the launch's where that is lower.
    pub(crate) budget: u64,
    /// The system's own budget.
    pub(crate) system: u64,
    /// The card's own memory in use, by the system's count.
    pub(crate) used: u64,
}

impl Figures {
    /// What the layer aims to stay under: the budget less a sixteenth of
    /// it, at least [`MARGIN_LEAST`].
    pub(crate) fn target(&self) -> u64 {
        self.budget.saturating_sub((self.budget / 16).max(MARGIN_LEAST))
    }

    /// The free space the streamed textures' heaps are held at while the
    /// use is near the target (`crate::mips` `Store::trim`): what the
    /// textures of the next frames take with no heap made. A sixteenth of
    /// the budget, between [`RESERVE_LEAST`] and [`RESERVE_MOST`].
    pub(crate) fn reserve(&self) -> u64 {
        (self.budget / 16).clamp(RESERVE_LEAST, RESERVE_MOST)
    }
}

/// The least margin between the budget and the target.
const MARGIN_LEAST: u64 = 256 << 20;
/// The bounds of [`Figures::reserve`].
const RESERVE_LEAST: u64 = 256 << 20;
const RESERVE_MOST: u64 = 1 << 30;

/// How long figures are held when no frame begins (a load), and the TTL
/// of the lock-free VRAM budget cache.
const HELD: Duration = Duration::from_millis(50);
const BUDGET_TTL_MS: u64 = 50;
/// High-water threshold (85% of budget): bypasses the 50 ms TTL for an
/// immediate refresh when VRAM usage (including bytes placed since the last
/// look) crosses above it.
const HIGH_WATER_NUM: u128 = 85;
const HIGH_WATER_DEN: u128 = 100;


/// Whether the lock-free VRAM budget TTL cache and non-blocking `poolheap`
/// optimizations are enabled (`LARP_CARDMEM_LOW01_OPT`, default ON).
pub(crate) const fn low01_opt_enabled() -> bool {
    true
}

fn is_high_water(budget: u64, used: u64, placed_since: u64) -> bool {
    budget > 0
        && u128::from(used.saturating_add(placed_since)) * HIGH_WATER_DEN
            > u128::from(budget) * HIGH_WATER_NUM
}

fn now_ms() -> u64 {
    static ORIGIN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_millis() as u64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CachedSnapshot {
    has_figures: bool,
    system: u64,
    used: u64,
    heaps: u64,
    updated_ms: u64,
}

impl CachedSnapshot {
    fn to_look(self, asked: u64) -> (Option<Figures>, u64) {
        let figures = self.has_figures.then(|| Figures {
            budget: if asked == 0 { self.system } else { self.system.min(asked) },
            system: self.system,
            used: self.used,
        });
        (figures, self.heaps)
    }
}

/// Lock-free seqlock cache for `QueryVideoMemoryInfo` (`video_memory`) results.
///
/// Steady-state readers perform pure atomic loads with zero mutexes and zero
/// D3DKMT kernel syscalls. When the 50 ms TTL expires or usage crosses >85% of
/// budget, a single thread refreshes via CAS while concurrent callers continue
/// reading the cached snapshot without blocking.
struct BudgetCache {
    seq: AtomicU64,
    has_figures: AtomicBool,
    system: AtomicU64,
    used: AtomicU64,
    heaps: AtomicU64,
    updated_ms: AtomicU64,
    refreshing: AtomicBool,
}

impl BudgetCache {
    const fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            has_figures: AtomicBool::new(false),
            system: AtomicU64::new(0),
            used: AtomicU64::new(0),
            heaps: AtomicU64::new(0),
            updated_ms: AtomicU64::new(0),
            refreshing: AtomicBool::new(false),
        }
    }

    fn read_snapshot(&self) -> Option<CachedSnapshot> {
        for _ in 0..16 {
            let s1 = self.seq.load(Ordering::Acquire);
            if s1 == 0 {
                return None;
            }
            if s1 & 1 != 0 {
                std::hint::spin_loop();
                continue;
            }
            let has_figures = self.has_figures.load(Relaxed);
            let system = self.system.load(Relaxed);
            let used = self.used.load(Relaxed);
            let heaps = self.heaps.load(Relaxed);
            let updated_ms = self.updated_ms.load(Relaxed);
            fence(Ordering::Acquire);
            let s2 = self.seq.load(Relaxed);
            if s1 == s2 {
                return Some(CachedSnapshot { has_figures, system, used, heaps, updated_ms });
            }
        }
        None
    }

    fn write_snapshot(&self, snap: CachedSnapshot) {
        let s = self.seq.load(Relaxed);
        self.seq.store(s.wrapping_add(1), Relaxed);
        fence(Ordering::Release);
        self.has_figures.store(snap.has_figures, Relaxed);
        self.system.store(snap.system, Relaxed);
        self.used.store(snap.used, Relaxed);
        self.heaps.store(snap.heaps, Relaxed);
        self.updated_ms.store(snap.updated_ms, Relaxed);
        let next_even = s.wrapping_add(2);
        self.seq.store(if next_even == 0 { 2 } else { next_even }, Ordering::Release);
    }

    fn get_or_refresh<F>(
        &self,
        now_ms: u64,
        asked: u64,
        placed_since: u64,
        on_refresh: impl FnOnce(Option<Figures>),
        fetch: F,
    ) -> (Option<Figures>, u64)
    where
        F: FnOnce() -> (Option<(u64, u64)>, u64),
    {
        let cached = self.read_snapshot();
        if let Some(snap) = cached {
            let age_ms = now_ms.saturating_sub(snap.updated_ms);
            let budget = if !snap.has_figures {
                0
            } else if asked == 0 {
                snap.system
            } else {
                snap.system.min(asked)
            };
            let high_water = snap.has_figures && is_high_water(budget, snap.used, placed_since);
            if age_ms < BUDGET_TTL_MS && !high_water {
                return snap.to_look(asked);
            }
        }

        if self.refreshing.compare_exchange(false, true, Ordering::Acquire, Relaxed).is_ok() {
            struct Reset<'a>(&'a AtomicBool);
            impl Drop for Reset<'_> {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::Release);
                }
            }
            let _guard = Reset(&self.refreshing);

            let (raw, heaps) = fetch();
            let snap = match raw {
                Some((system, used)) => CachedSnapshot { has_figures: true, system, used, heaps, updated_ms: now_ms },
                None => CachedSnapshot { has_figures: false, system: 0, used: 0, heaps, updated_ms: now_ms },
            };
            self.write_snapshot(snap);
            let res = snap.to_look(asked);
            on_refresh(res.0);
            return res;
        }

        if let Some(snap) = cached {
            return snap.to_look(asked);
        }

        let (raw, heaps) = fetch();
        let figures = raw.map(|(system, used)| Figures {
            budget: if asked == 0 { system } else { system.min(asked) },
            system,
            used,
        });
        (figures, heaps)
    }
}

static BUDGET_CACHE: BudgetCache = BudgetCache::new();

/// Whether to keep small retired scratch buffers. Called from the reaper,
/// so a stale or missing snapshot must not trigger a budget query.
pub(crate) fn cached_spare_room() -> bool {
    let Some(s) = BUDGET_CACHE.read_snapshot() else { return false };
    if now_ms().saturating_sub(s.updated_ms) > 500 {
        return false;
    }
    let Some(f) = s.to_look(ASKED.load(Relaxed)).0 else { return false };
    !is_high_water(f.budget, f.used, PLACED_SINCE.load(Relaxed)) && f.used < f.target()
}

/// The last look at the system: the frame and the time of it, what it
/// gave, and the bytes of the streamed textures' heaps then (legacy path
/// when `LARP_CARDMEM_LOW01_OPT=0`).
struct Look {
    frame: u64,
    at: Option<Instant>,
    figures: Option<Figures>,
    heaps: u64,
}

static LOOK: Mutex<Look> = Mutex::new(Look { frame: 0, at: None, figures: None, heaps: 0 });

fn look_legacy(host: &crate::host::Host) -> (Option<Figures>, u64) {
    let frame = crate::frame::current();
    let mut l = LOOK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if l.at.is_some_and(|at| l.frame == frame && at.elapsed() < HELD) {
        return (l.figures, l.heaps);
    }
    let asked = ASKED.load(Relaxed);
    l.figures = host.video_memory().map(|[system, used, ..]| Figures {
        budget: if asked == 0 { system } else { system.min(asked) },
        system,
        used,
    });
    l.heaps = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps);
    PLACED_SINCE.store(0, Relaxed);
    (l.frame, l.at) = (frame, Some(Instant::now()));
    add(LOOKS, 1);
    if l.figures.is_some_and(|f| f.used > f.target()) {
        add(LOOKS_OVER, 1);
    }
    let (figures, heaps) = (l.figures, l.heaps);
    drop(l);
    crate::texheap::keep_spares(spare_blocks(figures));
    (figures, heaps)
}

/// Empty heaps each of the streamed textures' pools keeps while the use is
/// at or under the target: 64 of them, 4 GiB of a pool.
pub(crate) const SPARES_ROOM: usize = 64;
/// The same while the use is over the target, or the system reports no
/// figures.
pub(crate) const SPARES_TIGHT: usize = 2;

/// How many empty heaps each of the streamed textures' pools keeps, by the
/// card's memory: [`SPARES_ROOM`] with the use at or under the target, else
/// [`SPARES_TIGHT`].
pub(crate) fn spare_blocks(figures: Option<Figures>) -> usize {
    match figures {
        Some(f) if f.used <= f.target() => SPARES_ROOM,
        _ => SPARES_TIGHT,
    }
}

/// The figures of this look and the streamed textures' heaps' bytes at the
/// look that gave them; under `LARP_CARDMEM_LOW01_OPT=1` (default), served
/// lock-free from a 50 ms TTL cache with immediate >85% high-water refresh.
fn look() -> (Option<Figures>, u64) {
    // Upload command buffers can cause heap creation while the host is
    // still being built. A budget query must never try to build the host
    // recursively or cache the missing device as a real budget sample.
    let Some(host) = crate::host::initialized(crate::host::host_cell()) else {
        return (None, 0);
    };
    if !low01_opt_enabled() {
        return look_legacy(host);
    }
    let asked = ASKED.load(Relaxed);
    let placed = PLACED_SINCE.load(Relaxed);
    BUDGET_CACHE.get_or_refresh(
        now_ms(),
        asked,
        placed,
        |figures| {
            PLACED_SINCE.store(0, Relaxed);
            add(LOOKS, 1);
            if figures.is_some_and(|f| f.used > f.target()) {
                add(LOOKS_OVER, 1);
            }
        },
        || {
            let raw = host.video_memory().map(|[system, used, ..]| (system, used));
            let heaps = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps);
            (raw, heaps)
        },
    )
}

/// The card's memory as the layer goes by it this frame; `None`: the
/// system reports no figures.
pub(crate) fn figures() -> Option<Figures> {
    look().0
}

/// The texture detail the player asked for (`larp_game` `settings.rs`
/// `Target::TextureDetail`): how many levels below the title's choice every
/// streamed texture is asked for, 0 to 2. The title's own band choice is
/// replaced whole by one that takes this many bands off its answer
/// (`apps/larp` `hooks.rs` `stream_band`); the title then drops the
/// levels through its own jobs and sets its own views. Textures loaded
/// whole with their resource have no bands and keep every level.
static TEXTURE_DROP: AtomicU64 = AtomicU64::new(0);

/// Whether the title's band choice is the layer's (`stream_band` placed).
static TEXTURE_DROP_PLACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The player's texture detail: `levels` below the title's choice.
pub fn ask_texture_drop(levels: u32) {
    let levels = levels.min(MOST_TEXTURE_DROP);
    if TEXTURE_DROP.swap(u64::from(levels), Relaxed) != u64::from(levels) {
        tracing::info!("card memory: streamed textures {levels} levels below the title's choice");
    }
}

/// The most levels [`ask_texture_drop`] takes: the bands are four, and the
/// coarsest stays.
const MOST_TEXTURE_DROP: u32 = 2;

/// The levels below the title's choice; read at every band the title
/// chooses.
pub fn texture_drop() -> u32 {
    TEXTURE_DROP.load(Relaxed) as u32
}

/// The title's band choice is the layer's: [`ask_texture_drop`] reaches it.
pub fn texture_drop_placed() {
    TEXTURE_DROP_PLACED.store(true, Relaxed);
}

/// The texture detail's line for the menu: empty when it takes effect.
pub fn texture_drop_status() -> String {
    if TEXTURE_DROP_PLACED.load(Relaxed) {
        String::new()
    } else {
        larp_core::i18n::text("status.texture_drop_inactive").to_owned()
    }
}

/// Whether the streamed textures' heaps may grow by `bytes`: the use, with
/// what those heaps grew by since the frame's look, stays at or under the
/// target. With no figures, they may.
pub(crate) fn may_grow(bytes: u64) -> bool {
    let (Some(f), at_look) = look() else { return true };
    let grown = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps.saturating_sub(at_look));
    f.used + grown + bytes <= f.target()
}

/// Whether a copy of title memory of `bytes` may be made in the card's
/// memory instead of the PC's (`crate::shadow`): with it the use stays
/// under four fifths of the budget. Copies are made as the world loads,
/// before its textures and targets are on the card: the fifth is theirs.
/// With no figures, it may. What was allowed since the frame's look is
/// counted with the use: a load makes many copies between two looks.
pub(crate) fn may_place(bytes: u64) -> bool {
    let Some(f) = figures() else { return true };
    let may = f.used + PLACED_SINCE.load(Relaxed) + bytes <= f.budget / 10 * 8;
    if may {
        PLACED_SINCE.fetch_add(bytes, Relaxed);
    }
    may
}

/// Whether the host copies of the title's alias pool share memory as the
/// title's resources share pages (`crate::poolheap`): on a card whose
/// budget is under [`SHARE_UNDER`]. Sharing saves memory and nothing else,
/// so a card with room keeps a host copy of its own for each resource.
/// `LARP_ALIAS_SHARE=1` or `0` says it for the run, whatever the card.
pub(crate) fn share_pool() -> bool {
    static ASKED: std::sync::LazyLock<Option<bool>> =
        std::sync::LazyLock::new(|| match std::env::var("LARP_ALIAS_SHARE").as_deref() {
            Ok("1") => Some(true),
            Ok("0") => Some(false),
            _ => None,
        });
    // By the first figures there are, and then for the run: the budget
    // moves while the title runs, and a pool laid out is not taken apart.
    static BY_BUDGET: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    ASKED.unwrap_or_else(|| match BY_BUDGET.get() {
        Some(&share) => share,
        None => figures().is_some_and(|f| *BY_BUDGET.get_or_init(|| f.budget < SHARE_UNDER)),
    })
}

/// The budget under which the alias pool's host copies share memory
/// ([`share_pool`]): as a Series S, with a host copy each, the layer held
/// 9.4 to 9.7 GB on the card. (The system's budget is under the card's
/// size: a card of 10 GB has about 9.)
const SHARE_UNDER: u64 = 10 << 30;

/// The bytes [`may_place`] allowed since the last look at the system.
static PLACED_SINCE: AtomicU64 = AtomicU64::new(0);

// What was given up and what went past the target, since the last line.
const LOOKS: usize = 0;
const LOOKS_OVER: usize = 1;
/// Kept textures dropped for the target, and their bytes.
pub(crate) const KEPT_DROPPED: usize = 2;
pub(crate) const KEPT_DROPPED_BYTES: usize = 3;
/// Textures placed in a heap made past the target (no room in the heaps
/// there were), and textures larger than a heap, given one of their own.
pub(crate) const PAST_TARGET: usize = 4;
pub(crate) const OWN_HEAP: usize = 5;
/// Streamed textures placed; those of them placed on 4 KiB, and the bytes
/// that took less than the default alignment would have
/// (`crate::texheap`).
pub(crate) const PLACED: usize = 6;
pub(crate) const PLACED_SMALL: usize = 7;
pub(crate) const PLACED_SMALL_SAVED: usize = 8;
const COUNTS: usize = 9;

static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

/// Counts `n` of `what` (one of the constants above).
pub(crate) fn add(what: usize, n: u64) {
    COUNT[what].fetch_add(n, Relaxed);
}

/// The budget's part of the account's line (`crate::hostmem` `line`), with
/// `kept` bytes of kept textures and the account `a`; the counts are since
/// the last call.
pub(crate) fn line(a: &crate::hostmem::Account, kept: u64) -> String {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].swap(0, Relaxed));
    let mb = |b: u64| b >> 20;
    let Some(f) = figures() else {
        return "; the card's budget: the system reports no figures, so nothing is bounded".to_owned();
    };
    let mut by = [0u64; CLASSES.len()];
    for (pool, bytes) in a.largest(crate::hostmem::Place::Card) {
        by[class(pool) as usize] += bytes;
    }
    // The kept textures are the streamed pool's cache; the heaps' free
    // space is nobody's.
    let kept = kept.min(by[Class::TitleDemand as usize]);
    by[Class::TitleDemand as usize] -= kept;
    by[Class::Cache as usize] += kept + a.free[crate::hostmem::Place::Card as usize];
    let named: u64 = by.iter().sum();
    by[Class::Required as usize] += f.used.saturating_sub(named);
    let classes = CLASSES.iter().map(|&(class, name)| format!("{name} {}", mb(by[class as usize]))).collect::<Vec<_>>().join(", ");
    let heaps = crate::texheap::blocks().map_or(String::new(), |[blocks, pooled, all]| {
        format!(
            "; the streamed textures' heaps: {blocks} of {} MB, {} MB in heaps of one texture",
            mb(crate::texheap::BLOCK),
            mb(all.saturating_sub(pooled))
        )
    });
    format!(
        "; the card's budget: target {} of a budget of {}{}, the use {} it by {}; by class: {classes} (what no pool names \
         is with the required){heaps}; since the last line: {} of {} looks over the target, {} kept textures dropped for \
         it ({} MB), {} textures placed in a heap made past it, {} given a heap of their own; of {} streamed textures \
         placed {} on 4 KiB, {} MB less than at 64 KiB",
        mb(f.target()),
        mb(f.budget),
        if f.budget < f.system { " (--card-budget)" } else { "" },
        if f.used > f.target() { "over" } else { "under" },
        mb(f.used.abs_diff(f.target())),
        c[LOOKS_OVER],
        c[LOOKS],
        c[KEPT_DROPPED],
        mb(c[KEPT_DROPPED_BYTES]),
        c[PAST_TARGET],
        c[OWN_HEAP],
        c[PLACED],
        c[PLACED_SMALL],
        mb(c[PLACED_SMALL_SAVED]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low01_opt_env_defaults_on_and_respects_overrides() {
        assert!(parse_low01_opt_env(None));
        assert!(parse_low01_opt_env(Some("")));
        assert!(parse_low01_opt_env(Some("1")));
        assert!(parse_low01_opt_env(Some("true")));
        assert!(parse_low01_opt_env(Some("on")));
        assert!(parse_low01_opt_env(Some(" 1 ")));

        assert!(!parse_low01_opt_env(Some("0")));
        assert!(!parse_low01_opt_env(Some(" 0 ")));
        assert!(!parse_low01_opt_env(Some("false")));
        assert!(!parse_low01_opt_env(Some("FALSE")));
        assert!(!parse_low01_opt_env(Some("off")));
        assert!(!parse_low01_opt_env(Some("OFF")));
        assert!(!parse_low01_opt_env(Some("no")));

        let expected = parse_low01_opt_env(std::env::var("LARP_CARDMEM_LOW01_OPT").ok().as_deref());
        assert_eq!(low01_opt_enabled(), expected);
    }

    #[test]
    fn budget_cache_ttl_hit_expiry_and_high_water_bypass() {
        let cache = BudgetCache::new();
        let mut fetches = 0usize;
        let mut refreshes = 0usize;

        // 1. Cold cache triggers an initial fetch.
        let (fig, heaps) = cache.get_or_refresh(
            100,
            0,
            0,
            |_| refreshes += 1,
            || {
                fetches += 1;
                (Some((10_000, 5_000)), 1_000)
            },
        );
        assert_eq!(fetches, 1);
        assert_eq!(refreshes, 1);
        assert_eq!(fig, Some(Figures { budget: 10_000, system: 10_000, used: 5_000 }));
        assert_eq!(heaps, 1_000);

        // 2. Within 50 ms TTL (age = 49 ms) and below 85% high-water -> lock-free cache hit.
        let (fig, heaps) = cache.get_or_refresh(
            149,
            0,
            0,
            |_| refreshes += 1,
            || {
                fetches += 1;
                (Some((10_000, 6_000)), 2_000)
            },
        );
        assert_eq!(fetches, 1, "TTL hit must not invoke D3DKMT fetch");
        assert_eq!(refreshes, 1);
        assert_eq!(fig, Some(Figures { budget: 10_000, system: 10_000, used: 5_000 }));
        assert_eq!(heaps, 1_000);

        // 3. At exactly 85% (used + placed_since == 8_500 of 10_000) within TTL -> still a hit.
        let (fig, _) = cache.get_or_refresh(
            149,
            0,
            3_500,
            |_| refreshes += 1,
            || {
                fetches += 1;
                (Some((10_000, 8_500)), 2_000)
            },
        );
        assert_eq!(fetches, 1, "at exactly 85% must not bypass TTL");
        assert_eq!(fig.unwrap().used, 5_000);

        // 4. Crossing > 85% (used + placed_since == 8_501 of 10_000) within TTL -> immediate bypass!
        let (fig, heaps) = cache.get_or_refresh(
            149,
            0,
            3_501,
            |_| refreshes += 1,
            || {
                fetches += 1;
                (Some((10_000, 8_600)), 2_500)
            },
        );
        assert_eq!(fetches, 2, ">85% high-water must bypass TTL immediately");
        assert_eq!(refreshes, 2);
        assert_eq!(fig, Some(Figures { budget: 10_000, system: 10_000, used: 8_600 }));
        assert_eq!(heaps, 2_500);

        // 5. Stored usage itself > 85% (8_600 of 10_000) also bypasses TTL until pressure drops.
        let (fig, _) = cache.get_or_refresh(
            150,
            0,
            0,
            |_| refreshes += 1,
            || {
                fetches += 1;
                (Some((10_000, 4_000)), 2_000)
            },
        );
        assert_eq!(fetches, 3);
        assert_eq!(fig.unwrap().used, 4_000);

        // 6. TTL expiry (150 + 50 = 200 ms) refreshes even at low usage.
        let (fig, heaps) = cache.get_or_refresh(
            200,
            0,
            0,
            |_| refreshes += 1,
            || {
                fetches += 1;
                (Some((10_000, 4_200)), 2_100)
            },
        );
        assert_eq!(fetches, 4, "age == 50 ms must expire TTL");
        assert_eq!(refreshes, 4);
        assert_eq!(fig.unwrap().used, 4_200);
        assert_eq!(heaps, 2_100);

        // 7. Asked budget clamp applies immediately on cached reads without refetching.
        let (fig, _) = cache.get_or_refresh(
            210,
            6_000,
            0,
            |_| refreshes += 1,
            || {
                fetches += 1;
                (Some((10_000, 4_200)), 2_100)
            },
        );
        assert_eq!(fetches, 4);
        assert_eq!(fig, Some(Figures { budget: 6_000, system: 10_000, used: 4_200 }));
    }

    #[test]
    fn budget_cache_returns_stale_snapshot_nonblocking_when_refresh_in_flight() {
        let cache = BudgetCache::new();
        let _ = cache.get_or_refresh(10, 0, 0, |_| {}, || (Some((10_000, 3_000)), 500));

        // Simulate another thread currently inside QueryVideoMemoryInfo.
        cache.refreshing.store(true, Ordering::Release);
        let mut fetched = false;
        let (fig, heaps) = cache.get_or_refresh(
            500, // TTL expired
            0,
            0,
            |_| {},
            || {
                fetched = true;
                (Some((10_000, 9_000)), 999)
            },
        );
        cache.refreshing.store(false, Ordering::Release);

        assert!(!fetched, "must not block or duplicate fetch when refresh is in flight");
        assert_eq!(fig, Some(Figures { budget: 10_000, system: 10_000, used: 3_000 }));
        assert_eq!(heaps, 500);
    }
}
