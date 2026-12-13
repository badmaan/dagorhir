//! Host pipelines are made by workers, from the start on: every pipeline
//! the list of an earlier run names ([`listed`], `super::created`) and
//! every one the title creates is queued at once, and the title is kept at
//! its menu until the queue is empty ([`holding_input`]), with the count
//! across the top of the picture ([`progress`]). Translating a shader and
//! the host driver's compile take from milliseconds to seconds each, and
//! the title draws with any of its 84,000 pipelines with no word before:
//! made at the first draw, each held the title's thread for its making
//! (one run: 1,050 first uses in 19 minutes of driving, 809 made by
//! title threads).
//!
//! A draw or dispatch whose pipeline is still not made (a first run has no
//! list, and the title creates its second batch 23 s before its world)
//! asks for it ahead of the queue and waits ([`ready`]).
//!
//! Full precompile retains graphics pipelines in memory while commit
//! allows. Otherwise, release unused pipelines after caching their blobs.
//! A first draw can then recreate the pipeline from the driver blob.
//!
//! A compute pipeline is kept from its making on, as the title holds its
//! own: it creates each of its few thousand before its world. They are the
//! slowest to make again from a blob, a thread that dispatches with one not
//! made makes it itself, and a dispatch dropped meanwhile loses what later
//! passes and frames read ([`Pending::lasting`]).

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::Shader;
use super::host::{GraphicsState, HostPipeline};

mod prebind;

/// What a host pipeline is made from, and the host pipeline once made.
pub(crate) struct Pending {
    shaders: Vec<Arc<Shader>>,
    pub(crate) graphics: Option<Box<GraphicsState>>,
    queue_state: AtomicU8,
    /// One plus the index of the worker currently making it, or zero.
    maker: AtomicUsize,
    made: OnceLock<Option<HostPipeline>>,
    /// What identifies it across runs (shader containers and state).
    key: String,
    /// The frame a draw or dispatch first asked for it in ([`first_ask`]).
    asked: AtomicU64,
    /// It was made with nothing asking for it and released
    /// ([`Pending::make`]): the title's creation of it queues it no more
    /// ([`queue`]), the first draw or dispatch with it does.
    warmed: AtomicBool,
    /// Draws and dispatches dropped while it was being made: how many, the
    /// first and the last frame ([`note_dropped`]).
    #[cfg(feature = "diagnostics")]
    dropped: Mutex<Option<(u64, u64, u64)>>,
    /// A budgeted wait already dropped a draw or dispatch with this
    /// pipeline: never budget-drop it again (`ready` waits in full), so a
    /// one-time draw unknown to [`Pending::lasting`] can only be lost once
    /// per pipeline, not forever (#335).
    dropped_once: AtomicBool,
    /// The quad mask variant of this one's pipeline ([`Pending::quad_of`]),
    /// made with its graphics state.
    base: Option<Arc<Pending>>,
}

// SAFETY: D3D12 objects are free-threaded; the graphics state (whose input
// elements point into its own names) is only read after creation.
unsafe impl Send for Pending {}
// SAFETY: as above.
unsafe impl Sync for Pending {}

impl Pending {
    pub(crate) fn new(shaders: Vec<Arc<Shader>>, graphics: Option<Box<GraphicsState>>) -> Pending {
        let key = key_of(shaders.iter().map(|s| (s.stage, s.hash.as_str())), graphics.as_deref());
        Pending {
            shaders,
            graphics,
            queue_state: AtomicU8::new(NOT_QUEUED),
            maker: AtomicUsize::new(0),
            made: OnceLock::new(),
            key,
            asked: AtomicU64::new(u64::MAX),
            warmed: AtomicBool::new(false),
            #[cfg(feature = "diagnostics")]
            dropped: Mutex::new(None),
            dropped_once: AtomicBool::new(false),
            base: None,
        }
    }

    /// What the quad mask variant of `base`'s host pipeline is made from
    /// (`super::quad_pipeline`): the same shaders and graphics state, and a key
    /// of its own.
    pub(crate) fn quad_of(base: &Arc<Pending>) -> Pending {
        Pending {
            shaders: base.shaders.clone(),
            graphics: None,
            queue_state: AtomicU8::new(NOT_QUEUED),
            maker: AtomicUsize::new(0),
            made: OnceLock::new(),
            key: quad_key(&base.key),
            asked: AtomicU64::new(u64::MAX),
            warmed: AtomicBool::new(false),
            #[cfg(feature = "diagnostics")]
            dropped: Mutex::new(None),
            dropped_once: AtomicBool::new(false),
            base: Some(base.clone()),
        }
    }

    /// What identifies it across runs ([`key_of`]).
    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    /// Makes the host pipeline, and keeps it if it is a compute pipeline,
    /// if a draw has asked for it or if it cannot be made (which is kept
    /// as the answer); a graphics pipeline nothing has asked for is
    /// released, its blob on disk, and stands as not queued again. That
    /// choice is made under the queue's lock, where a first ask queues it
    /// ([`start`]): an ask before the choice is seen by it, and one after
    /// finds the pipeline not queued.
    fn make(&self) {
        if self.made.get().is_some() {
            return;
        }
        let trace_live = if crate::host::spike_jobs_enabled() && super::is_live_3d() {
            Some((Instant::now(), super::blobs::has_on_disk(&self.key)))
        } else {
            None
        };
        if let Some(why) = left_out(&self.shaders) {
            tracing::info!(pipeline = %self.key, reason = why, "pipeline: left out");
            let _ = self.made.set(None);
            let (lock, done) = &DONE;
            let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
            done.notify_all();
            return;
        }
        let host = || {
            if AFTER_BARRIER.load(Ordering::Acquire) {
                LATE_CREATIONS.fetch_add(1, Ordering::Relaxed);
                tracing::info!(key = %self.key, shaders = ?self.shaders, frame = crate::frame::current(),
                    quad = self.base.is_some(), "pipeline created after startup");
            }
            super::samplers::reset_run_own();
            match &self.base {
                None => HostPipeline::new(&self.shaders, self.graphics.as_deref(), false),
                Some(base) => {
                    let made = HostPipeline::new(&self.shaders, base.graphics.as_deref(), true);
                    if let Some(p) = &made {
                        tracing::debug!(shaders = ?self.shaders, pixel_stage_added = p.quad_stage, "quad mask variant: made");
                        #[cfg(feature = "diagnostics")]
                        crate::draw::quad_variant_made(p.quad_stage);
                    }
                    made
                }
            }
        };
        // A graphics pipeline nothing has asked for is made only for its
        // blob (released below), so not at all when its blob is there
        // already (`super::blobs::unless_on_disk`): at a start after the
        // first, the listed ones were all read and created from their blobs
        // and released again, 102,687 in 43 to 47 s of the menu's hold
        // (two runs: 17 GB of blobs read). A draw asking for it
        // since makes it now; one asking later finds it released.
        // In resident mode an existing blob must still become a live D3D12
        // object during warmup, including for a quad-mask variant. Graphics
        // pipelines that draws asked for in earlier runs (`drawn-pipelines.txt`)
        // are also kept resident unless opted out or Windows commit headroom is low.
        super::blobs::pipeline_key(&self.key);
        let compute = self.computes();
        let keep_drawn = !compute && keep_drawn_pipeline(&self.key);
        // A quad mask variant is kept once made, under the same commit
        // guard as the drawn ones: the runs list a few hundred
        // (`super::created::note_quad`) and make them while the title is
        // held; released there, each was made again at its first draw, and
        // drawn whole with its base pipeline until then ([`ready`]), which
        // shows (dithered clouds flickering).
        let keep_quad = !compute && keeps_quad_variant(self.base.is_some(), DRAWN_COMMIT_LOW.load(Ordering::Relaxed));
        // Both modes warm the catalog and wait on a miss. Compact also
        // keeps likely effects ready without retaining every unused PSO.
        let eager = !RETENTION_LIMITED.load(Ordering::Relaxed) && match warmup() {
            Warmup::Full => true,
            Warmup::Compact => compute || keep_drawn || keep_quad || startup_graphics(self),
            Warmup::Off => false,
        };
        let keep_resident = compute || keep_quad || keep_graphics_pipelines() || keep_drawn || eager;
        let only_cached_compute = skip_startup_wait()
            && compute
            && !super::created::is_hot_compute(&self.key)
            && self.asked.load(Ordering::Relaxed) == u64::MAX;
        if self.needs_blob_only(keep_resident) && super::manifest::has_blob(&self.key)
            && self.release_if_unasked(keep_resident)
        {
            super::blobs::PASSED_OVER.fetch_add(1, Ordering::Relaxed);
            super::manifest::SKIPPED.fetch_add(1, Ordering::Relaxed);
            let (lock, done) = &DONE;
            let _held = lock.lock().unwrap_or_else(|error| error.into_inner());
            done.notify_all();
            return;
        }
        let (mut made, passed) = if only_cached_compute {
            let (made, skipped_uncached) = super::blobs::only_if_on_disk(true, host);
            if skipped_uncached {
                let unasked = {
                    let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
                    if self.asked.load(Ordering::Relaxed) == u64::MAX {
                        self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
                        true
                    } else {
                        false
                    }
                };
                if unasked {
                    let (lock, done) = &DONE;
                    let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
                    done.notify_all();
                    return;
                }
                (host(), false)
            } else {
                (made, false)
            }
        } else {
            let warming = self.needs_blob_only(keep_resident);
            super::blobs::unless_on_disk(warming, host)
        };
        if passed {
            if self.release_if_unasked(keep_resident) {
                let (lock, done) = &DONE;
                let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
                done.notify_all();
                return;
            }
            made = host();
        }
        if made.is_none() || !self.release_if_unasked(keep_resident) {
            let kept = if compute { &KEPT_COMPUTE } else { &KEPT_FOR_DRAWS };
            let prev = kept.fetch_add(u64::from(made.is_some()), Ordering::Relaxed);
            if (keep_drawn || keep_quad) && made.is_some() && (prev + 1).is_multiple_of(DRAWN_COMMIT_CHECK_STRIDE) {
                refresh_drawn_commit_guard();
            }
            if eager && !compute && (prev + 1).is_multiple_of(128)
                && let Some(commit) = SystemCommit::sample()
                && commit.headroom() < LOW_COMMIT_HEADROOM_BYTES
                && !RETENTION_LIMITED.swap(true, Ordering::Relaxed)
            {
                commit.report(LOW_COMMIT_HEADROOM_BYTES, "startup retention limited");
            }
            let _ = self.made.set(made);
        } else {
            RELEASED.fetch_add(1, Ordering::Relaxed);
            drop(made);
        }
        {
            let (lock, done) = &DONE;
            let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
            done.notify_all();
        }
        if let Some((started, had_blob)) = trace_live {
            let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            if elapsed_ms >= 20.0 {
                let shaders: Vec<&str> = self.shaders.iter().map(|s| s.hash.as_str()).collect();
                tracing::warn!(
                    "SPIKE_PSO_MAKE kind={} had_blob={} elapsed_ms={:.1} quad={} key={} shaders=[{}]",
                    self.stall_kind(),
                    had_blob,
                    elapsed_ms,
                    self.base.is_some(),
                    self.key,
                    shaders.join(","),
                );
            }
        }
        #[cfg(feature = "diagnostics")]
        if let Some((count, first, last)) = self.dropped.lock().unwrap_or_else(|e| e.into_inner()).take() {
            tracing::debug!(
                count,
                first,
                last,
                shaders = %self.named(),
                "pipeline: made after draws or dispatches with it were dropped while it was being made"
            );
        }
    }

    /// Leaves a disk-warmed pipeline available to be queued by its first
    /// draw. An ask racing the warmup observes this change under QUEUE.
    pub(super) fn release_if_unasked(&self, keep_resident: bool) -> bool {
        if keep_resident {
            return false;
        }
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        if self.asked.load(Ordering::Relaxed) != u64::MAX {
            return false;
        }
        self.warmed.store(true, Ordering::Relaxed);
        self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
        true
    }

    pub(super) fn needs_blob_only(&self, keep_resident: bool) -> bool {
        !keep_resident && self.asked.load(Ordering::Relaxed) == u64::MAX
    }

    /// Whether it is a compute pipeline.
    fn computes(&self) -> bool {
        matches!(self.shaders.as_slice(), [only] if only.stage == "compute")
    }

    /// A shared shader container and the pixel quad variant, if present.
    fn stage_keys(&self) -> impl Iterator<Item = usize> + '_ {
        let quad = self.base.is_some();
        self.shaders.iter().map(move |shader| {
            Arc::as_ptr(shader) as usize | usize::from(quad && shader.stage == "pixel")
        })
    }

    /// Its graphics state, traversing `self.base` for derived quad-mask PSOs.
    #[inline]
    fn graphics_state(&self) -> Option<&GraphicsState> {
        self.graphics
            .as_deref()
            .or_else(|| self.base.as_deref().and_then(|b| b.graphics.as_deref()))
    }

    /// Whether this pipeline is a depth-tested 3D geometry PSO (traversing
    /// `self.base` for derived quad-mask variants).
    #[inline]
    fn is_depth_tested_geometry(&self) -> bool {
        self.graphics_state().is_some_and(GraphicsState::is_depth_tested_geometry)
    }

    /// Short classification label for `>= 50 ms` pipeline stall telemetry.
    #[inline]
    fn stall_kind(&self) -> &'static str {
        if self.computes() {
            "compute"
        } else if self.lasting() {
            "bake"
        } else if self.is_depth_tested_geometry() {
            "graphics_depth"
        } else {
            "graphics_no_depth"
        }
    }

    #[inline]
    fn render_target_count(&self) -> u32 {
        self.graphics_state().map_or(0, |g| g.targets.NumRenderTargets)
    }


    /// Whether what a draw or dispatch with it would have written can be
    /// lost for good when it is dropped ([`wait_lasting`]): a dispatch's
    /// results are read by later passes and frames, and the title's
    /// decoration bake draws its characters' skin once, while it loads.
    fn lasting(&self) -> bool {
        self.computes()
            || self.shaders.iter().any(|s| crate::draw::BAKE_PIXEL_SHADERS.contains(&s.hash.as_str()))
    }

    /// Its shaders with the title's names for them, from their containers
    /// (diagnostics).
    #[cfg(feature = "diagnostics")]
    fn named(&self) -> String {
        let named: Vec<String> = self
            .shaders
            .iter()
            .map(|s| format!("{} {} {}", s.stage, s.hash, entry_name(&s.container).unwrap_or("?")))
            .collect();
        named.join(", ")
    }
}

/// What identifies a title pipeline across runs: its shaders, by stage and
/// container hash, and all its graphics state holds.
pub(crate) fn key_of<'a>(shaders: impl Iterator<Item = (&'a str, &'a str)>, graphics: Option<&GraphicsState>) -> String {
    let mut key = blake3::Hasher::new();
    for (stage, hash) in shaders {
        key.update(stage.as_bytes());
        key.update(hash.as_bytes());
    }
    key.update(graphics.map(|g| g.describe()).unwrap_or_default().as_bytes());
    key.finalize().to_hex()[..32].to_owned()
}

/// The title's name of a shader (`PS_<name>_<hash>_Wrapped`), as its
/// container holds it (diagnostics).
#[cfg(feature = "diagnostics")]
fn entry_name(container: &[u8]) -> Option<&str> {
    const END: &[u8] = b"_Wrapped";
    let end = container.windows(END.len()).position(|w| w == END)? + END.len();
    let start = container[..end]
        .iter()
        .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
        .map_or(0, |i| i + 1);
    std::str::from_utf8(&container[start..end]).ok()
}

/// A draw or dispatch with `p` was dropped while it was being made
/// (diagnostics): its first such drop is said at once, with the shaders'
/// names; how many there were, and in which frames, when it is made. (The
/// frame lines' counts of drops by reason cover one second in five.)
#[cfg(feature = "diagnostics")]
pub(crate) fn note_dropped(p: &Pending) {
    let frame = crate::frame::current();
    let mut dropped = p.dropped.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((count, _, last)) = dropped.as_mut() {
        *count += 1;
        *last = frame;
        return;
    }
    *dropped = Some((1, frame, frame));
    drop(dropped);
    tracing::debug!(
        frame,
        lasting = p.lasting(),
        shaders = %p.named(),
        "pipeline: a draw or dispatch dropped while it is being made (the first with this pipeline)"
    );
}

/// Why a pipeline has no host pipeline (diagnostics): its shaders that do
/// not translate, else "refused" or "being made"; `None` if it has one.
#[cfg(feature = "diagnostics")]
pub(crate) fn missing(p: &Pending) -> Option<String> {
    match p.made.get() {
        Some(Some(_)) => None,
        None => Some("being made".into()),
        Some(None) => {
            let failed: Vec<String> = p
                .shaders
                .iter()
                .filter(|s| matches!(s.translated.get(), Some(None)))
                .map(|s| format!("{} {}", s.stage, s.hash))
                .collect();
            Some(if failed.is_empty() {
                format!("refused {:?}", p.shaders)
            } else {
                failed.join(" + ")
            })
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Warmup { Off, Compact, Full }

fn warmup_mode(setting: Option<&str>, automatic: bool, enough_ram: bool, headroom: u64) -> Warmup {
    match setting.map(str::trim) {
        Some("1") => Warmup::Full,
        Some("0") => Warmup::Off,
        Some("compact") => Warmup::Compact,
        _ if !automatic => Warmup::Off,
        _ if enough_ram && headroom >= 32 << 30 => Warmup::Full,
        _ => Warmup::Compact,
    }
}

pub(crate) fn precompile() -> bool {
    warmup() != Warmup::Off
}

fn warmup() -> Warmup {
    static MODE: OnceLock<Warmup> = OnceLock::new();
    *MODE.get_or_init(|| {
        use windows_sys::Win32::System::SystemInformation::GetPhysicallyInstalledSystemMemory;
        let automatic = KEEP_GRAPHICS_PIPELINES.get() != Some(&false)
            && !crate::host::on_wine()
            && !preload_asked(std::env::var("LARP_PRELOAD").ok().as_deref())
            && !["LARP_SKIP_STARTUP_WAIT", "LARP_ACTIVE_STARTUP_WAIT"].iter()
                .any(|key| std::env::var_os(key).is_some_and(|v| v == "1"));
        // Firmware can leave a 64 GiB system reporting only 61 GiB usable.
        let mut kib = 0;
        // SAFETY: the system writes the installed memory size into our u64.
        let enough_ram = if unsafe { GetPhysicallyInstalledSystemMemory(&mut kib) } != 0 {
            kib >= 64 << 20
        } else {
            total_ram_gib().is_some_and(|gib| gib >= 60)
        };
        warmup_mode(std::env::var("LARP_PRECOMPILE_PIPELINES").ok().as_deref(), automatic,
            enough_ram, SystemCommit::sample().map_or(0, |c| c.headroom()))
    })
}

static AFTER_BARRIER: AtomicBool = AtomicBool::new(false);
static LATE_REQUESTS: AtomicU64 = AtomicU64::new(0);
static LATE_TRANSLATIONS: AtomicU64 = AtomicU64::new(0);
static LATE_CREATIONS: AtomicU64 = AtomicU64::new(0);
static LATE_COMPILES: AtomicU64 = AtomicU64::new(0);
static LATE_WAITS: AtomicU64 = AtomicU64::new(0);
static LATE_US: AtomicU64 = AtomicU64::new(0);
static RETENTION_LIMITED: AtomicBool = AtomicBool::new(false);

pub(super) fn translating() {
    if AFTER_BARRIER.load(Ordering::Acquire) {
        LATE_TRANSLATIONS.fetch_add(1, Ordering::Relaxed);
    }
}

pub(super) fn compiling() {
    if AFTER_BARRIER.load(Ordering::Acquire) {
        LATE_COMPILES.fetch_add(1, Ordering::Relaxed);
    }
}

/// Counters are cumulative from the last startup barrier, including work
/// before the first 3D present. Include cache loads and sub-ms waits too.
pub(crate) fn report_precompile() {
    if !AFTER_BARRIER.load(Ordering::Acquire) {
        return;
    }
    tracing::info!(
        requests = LATE_REQUESTS.load(Ordering::Relaxed),
        translations = LATE_TRANSLATIONS.load(Ordering::Relaxed),
        creates = LATE_CREATIONS.load(Ordering::Relaxed),
        compiles = LATE_COMPILES.load(Ordering::Relaxed),
        waits = LATE_WAITS.load(Ordering::Relaxed),
        wait_us = LATE_US.load(Ordering::Relaxed),
        "pipelines after startup"
    );
}

static KEEP_GRAPHICS_PIPELINES: OnceLock<bool> = OnceLock::new();

// The resident gameplay run reached about 65 GiB of process private commit.
// Warn about comparable workloads at startup without imposing a hard limit.
const STARTUP_COMMIT_HEADROOM_BYTES: u64 = 64 << 30;
const LOW_COMMIT_HEADROOM_BYTES: u64 = 8 << 30;
/// Stop retaining additional previously-drawn graphics pipelines once Windows
/// commit headroom drops below 4 GiB so 16-32 GiB PCs cannot OOM.
const DRAWN_LOW_COMMIT_HEADROOM_BYTES: u64 = 4 << 30;
const DRAWN_COMMIT_CHECK_STRIDE: u64 = 64;
const COMMIT_SAMPLE_INTERVAL: Duration = Duration::from_secs(30);

static DRAWN_COMMIT_LOW: AtomicBool = AtomicBool::new(false);
static DRAWN_COMMIT_WARNED: AtomicBool = AtomicBool::new(false);

fn parse_keep_drawn_pipelines(value: Option<&str>) -> bool {
    !value.is_some_and(|v| {
        matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")
    })
}

fn keep_drawn_pipelines_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        // The same reading as the preload run's own check (`preload_asked`),
        // so `LARP_PRELOAD=0 ` (cmd keeps the space) is a normal run here too.
        let preload = preload_asked(std::env::var("LARP_PRELOAD").ok().as_deref());
        !preload && parse_keep_drawn_pipelines(std::env::var("LARP_KEEP_DRAWN_PIPELINES").ok().as_deref())
    })
}

fn drawn_commit_headroom_low(headroom_bytes: u64) -> bool {
    headroom_bytes < DRAWN_LOW_COMMIT_HEADROOM_BYTES
}

fn refresh_drawn_commit_guard() {
    if DRAWN_COMMIT_LOW.load(Ordering::Relaxed) {
        return;
    }
    if let Some(commit) = SystemCommit::sample()
        && drawn_commit_headroom_low(commit.headroom())
    {
        DRAWN_COMMIT_LOW.store(true, Ordering::Relaxed);
        if !DRAWN_COMMIT_WARNED.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                used_mib = commit.used >> 20,
                limit_mib = commit.limit >> 20,
                headroom_mib = commit.headroom() >> 20,
                floor_mib = DRAWN_LOW_COMMIT_HEADROOM_BYTES >> 20,
                "pipelines: Windows commit headroom fell below 4 GiB; pausing drawn-pipeline and quad mask variant retention to avoid OOM"
            );
        }
    }
}

fn drawn_set() -> &'static std::collections::HashSet<String> {
    static DRAWN: OnceLock<std::collections::HashSet<String>> = OnceLock::new();
    DRAWN.get_or_init(|| {
        refresh_drawn_commit_guard();
        let drawn = super::created::drawn();
        tracing::info!(
            count = drawn.len(),
            "pipelines: graphics pipelines draws asked for in earlier runs are kept resident (LARP_KEEP_DRAWN_PIPELINES=0 to disable)"
        );
        drawn
    })
}

fn drawn_before(key: &str) -> bool {
    drawn_set().contains(key)
}

fn drawn_known_count() -> usize {
    drawn_set().len()
}

/// Whether a quad mask variant is kept resident once made: yes, unless the
/// Windows commit headroom fell below the drawn-pipeline floor
/// ([`refresh_drawn_commit_guard`]), which pauses this retention as it does
/// the drawn pipelines'.
fn keeps_quad_variant(is_quad_variant: bool, commit_low: bool) -> bool {
    is_quad_variant && !commit_low
}

fn keep_drawn_pipeline(key: &str) -> bool {
    keep_drawn_pipelines_enabled() && !DRAWN_COMMIT_LOW.load(Ordering::Relaxed) && drawn_before(key)
}

/// Sets the startup policy before any host pipelines are created.
pub fn configure_graphics_pipeline_residency(choice: Option<bool>) {
    if let Some(keep) = choice {
        let _ = KEEP_GRAPHICS_PIPELINES.set(keep);
    }
    let keep = keep_graphics_pipelines();
    tracing::info!(unconditional = keep, precompile = precompile(), mode = ?warmup(), "pipelines: graphics pipeline residency");
    if keep || warmup() == Warmup::Full {
        if let Some(commit) = SystemCommit::sample() {
            commit.report(STARTUP_COMMIT_HEADROOM_BYTES, "startup");
        } else {
            tracing::warn!("resident graphics pipelines: could not read Windows system commit");
        }
    }
}

fn keep_graphics_pipelines() -> bool {
    KEEP_GRAPHICS_PIPELINES.get() == Some(&true)
}

struct SystemCommit {
    used: u64,
    limit: u64,
}

impl SystemCommit {
    fn sample() -> Option<Self> {
        use windows_sys::Win32::System::ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION};
        let size = size_of::<PERFORMANCE_INFORMATION>() as u32;
        let mut info = PERFORMANCE_INFORMATION {
            cb: size,
            ..Default::default()
        };
        // SAFETY: the buffer and its size describe a writable PERFORMANCE_INFORMATION.
        if unsafe { K32GetPerformanceInfo(&mut info, size) } == 0 || info.PageSize == 0 || info.CommitLimit == 0 {
            return None;
        }
        Some(Self {
            used: (info.CommitTotal as u64).saturating_mul(info.PageSize as u64),
            limit: (info.CommitLimit as u64).saturating_mul(info.PageSize as u64),
        })
    }

    fn headroom(&self) -> u64 {
        self.limit.saturating_sub(self.used)
    }

    fn report(&self, threshold: u64, phase: &str) {
        let used_mib = self.used >> 20;
        let limit_mib = self.limit >> 20;
        let headroom_mib = self.headroom() >> 20;
        if self.headroom() < threshold {
            tracing::warn!(
                phase, used_mib, limit_mib, headroom_mib,
                warning_below_mib = threshold >> 20,
                "resident graphics pipelines: Windows commit headroom is low. Close other apps, check the Windows page file, or disable pipeline retention and restart."
            );
        } else {
            tracing::info!(phase, used_mib, limit_mib, headroom_mib, "resident graphics pipelines: Windows system commit");
        }
    }
}

/// Graphics pipelines kept for draws, including those retained at warmup, compute
/// pipelines (all kept), and the graphics pipelines released as soon as
/// made because nothing had asked ([`Pending::make`]).
static KEPT_FOR_DRAWS: AtomicU64 = AtomicU64::new(0);
static KEPT_COMPUTE: AtomicU64 = AtomicU64::new(0);
static RELEASED: AtomicU64 = AtomicU64::new(0);

/// Signalled whenever a worker has made a pipeline.
static DONE: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

/// Waiting allowed per title frame, over all threads.
const WAIT_BUDGET: Duration = Duration::from_millis(500);

/// Pipelines queued and not made yet.
static WAITING: AtomicU64 = AtomicU64::new(0);

/// Pipelines queued and not made yet (for the frame line).
pub(crate) fn waiting() -> u64 {
    WAITING.load(Ordering::Relaxed)
}

/// The host pipeline if it is made (or is made within the frame's budget);
/// queues it on first use.
pub(crate) fn ready(p: &Arc<Pending>) -> Option<&HostPipeline> {
    if crate::etw_submit_opt_enabled() {
        if p.asked.load(Ordering::Relaxed) != u64::MAX
            && let Some(made) = p.made.get()
        {
            return made.as_ref();
        }
    }
    let frame = crate::frame::current();
    if p.asked.load(Ordering::Relaxed) == u64::MAX
        && p.asked.compare_exchange(u64::MAX, frame, Ordering::SeqCst, Ordering::Relaxed).is_ok()
    {
        if AFTER_BARRIER.load(Ordering::Acquire) {
            LATE_REQUESTS.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(base) = &p.base {
            // The next start makes the variant with its pipeline ([`listed`]).
            super::created::note_quad(&base.key);
        }
        if p.computes() {
            // The next start pins it at Tier-0 in `hot-compute-psos.txt`.
            super::created::note_hot_compute(&p.key);
        } else {
            // The next start keeps it resident once made ([`drawn_before`]).
            super::created::note_drawn(&p.key);
        }
    }
    if p.made.get().is_none() {
        let cull = p.shaders.iter().any(|s| s.cull) && crate::cullfirst::on();
        start(p, REQUESTED);
        if precompile() || cull {
            let late = AFTER_BARRIER.load(Ordering::Acquire).then(Instant::now);
            wait_for(p, frame);
            if let Some(began) = late {
                let us = began.elapsed().as_micros() as u64;
                LATE_WAITS.fetch_add(1, Ordering::Relaxed);
                LATE_US.fetch_add(us, Ordering::Relaxed);
                tracing::warn!(us, frame, key = %p.key, shaders = ?p.shaders, "pipeline missed startup");
            }
        } else {
            if should_async_skip_geometry(
                selective_async_pso_enabled(),
                p.lasting(),
                p.is_depth_tested_geometry(),
            ) {
                return None;
            }
            match budgeted_wait(
                p.lasting(),
                p.base.is_some(),
                p.dropped_once.load(Ordering::Relaxed),
                pipeline_wait_budget(),
                quad_variant_waits(),
            ) {
                BudgetedWait::SkipQuadVariant => {
                    // `quad_mask` variant: `draw::State::quad_pipeline` seamlessly falls
                    // back to the already-compiled `base` pipeline while workers compile
                    // this variant in the background. Spend 0 ms of the frame's wait
                    // budget so normal pipelines keep the full budget.
                }
                BudgetedWait::Wait(budget) => {
                    wait_budgeted(p, frame, budget);
                    if p.made.get().is_none() {
                        // This pipeline has now lost a draw to the budget once;
                        // the next ask waits in full (below), so an unknown
                        // one-time draw can only be lost once, never forever.
                        p.dropped_once.store(true, Ordering::Relaxed);
                    }
                }
                BudgetedWait::DefaultPath => {
                    if waits_for_all() {
                        wait_for(p, frame);
                    } else {
                        wait(p, frame);
                        if p.made.get().is_none() && p.lasting() && p.asked.load(Ordering::Relaxed) == frame {
                            wait_lasting(p, frame);
                        }
                    }
                }
            }
        }
    }
    p.made.get()?.as_ref()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BudgetedWait {
    SkipQuadVariant,
    Wait(Duration),
    DefaultPath,
}

/// A quad mask variant that is not lasting is never waited for unless
/// `LARP_QUAD_VARIANT_WAIT=1` ([`quad_variant_waits`]), with or without a
/// wait budget: its draw has the base pipeline meanwhile
/// (`draw::State::quad_pipeline`). A lasting one (its pixel program bakes
/// into a target kept across frames) keeps the default wait: drawn whole
/// there, the pixels the mask leaves out would stay.
fn budgeted_wait(
    lasting: bool,
    is_quad_variant: bool,
    dropped_once: bool,
    budget: Option<Duration>,
    quad_variant_waits: bool,
) -> BudgetedWait {
    if lasting {
        return BudgetedWait::DefaultPath;
    }
    if is_quad_variant && !quad_variant_waits {
        return BudgetedWait::SkipQuadVariant;
    }
    match budget {
        Some(_) if !lasting && is_quad_variant => BudgetedWait::SkipQuadVariant,
        Some(d) if !lasting && !dropped_once => BudgetedWait::Wait(d),
        _ => BudgetedWait::DefaultPath,
    }
}

/// Whether a draw waits for its quad mask variant (`Pending::quad_of`)
/// being made, `LARP_QUAD_VARIANT_WAIT=1` (the earlier behaviour). By
/// default it does not: a variant not made yet is made on the thread that
/// waits for it, the title's, a graphics compile of up to 2.7 s in one run
/// at sea with the whole frame held. Drawn with its base pipeline meanwhile,
/// the draw covers the pixels the mask would leave out, for the frames until
/// the workers have made the variant.
fn quad_variant_waits() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_QUAD_VARIANT_WAIT").as_deref() == Ok("1");
        if on {
            tracing::info!("pipelines: draws wait for their quad mask variant being made (LARP_QUAD_VARIANT_WAIT)");
        }
        on
    })
}

fn parse_wait_budget(raw: Option<&str>) -> Option<Duration> {
    let ms = raw?.trim().parse::<u64>().ok()?;
    (ms > 0).then(|| Duration::from_millis(ms))
}

/// Selective async compilation: skips waiting on depth-tested 3D geometry PSOs
/// while background workers compile them, keeping `compute`, `bake`, and
/// `graphics_no_depth` strictly synchronous.
const fn selective_async_pso_enabled() -> bool {
    true
}

#[inline]
fn should_async_skip_geometry(
    selective_async_on: bool,
    lasting: bool,
    depth_tested_geometry: bool,
) -> bool {
    selective_async_on && !lasting && depth_tested_geometry
}

const STALL_TELEMETRY_THRESHOLD: Duration = Duration::from_millis(50);

fn log_pipeline_stall(p: &Pending, waited: Duration, made_here: bool, frame: u64) {
    if waited < STALL_TELEMETRY_THRESHOLD {
        return;
    }
    tracing::warn!(
        ms = waited.as_millis() as u64,
        kind = p.stall_kind(),
        rts = p.render_target_count(),
        made_here,
        frame,
        key = %p.key,
        quad_base = p.base.as_ref().map_or("", |base| base.key.as_str()),
        shaders = ?p.shaders,
        "pipeline: >= 50 ms wait stall"
    );
}

/// Opt-in per-frame wait budget (`LARP_PIPELINE_WAIT_MS=<ms>`) for
/// non-lasting graphics pipelines. Unset or 0 keeps the default wait path.
fn pipeline_wait_budget() -> Option<Duration> {
    static BUDGET: OnceLock<Option<Duration>> = OnceLock::new();
    *BUDGET.get_or_init(|| {
        let budget = parse_wait_budget(std::env::var("LARP_PIPELINE_WAIT_MS").ok().as_deref());
        if let Some(d) = budget {
            tracing::info!(
                budget_ms = d.as_millis() as u64,
                "pipelines: graphics pipelines use opt-in per-frame wait budget (LARP_PIPELINE_WAIT_MS)"
            );
        }
        budget
    })
}

/// Whether a draw or dispatch whose pipeline is being made waits for it,
/// however long that takes: nothing is dropped for a pipeline that is
/// being made. On where the title's watchdog can be fed
/// ([`feed_watchdog_at`]: this build of the title); otherwise the frame's
/// budget ([`wait`]) and the waits past it ([`wait_lasting`]).
///
/// Two cold runs dropped the first frames of work the title
/// sets up once and then carries from frame to frame (hair strands, the
/// sky's and the lights' caches), and stayed wrong minutes after every
/// pipeline was made (hair broken, the scene darker); a warm run,
/// same build, dropped almost nothing and was right. A warm run's late
/// pipeline is rare (18 first drops in all of it) and costs one load or
/// compile (a tenth of a second mostly; graphics ones are made on the
/// waiting thread), so it is waited for too.
fn waits_for_all() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = HEARTBEAT.load(Ordering::Relaxed) != 0;
        tracing::info!(
            on,
            "pipelines: draws and dispatches wait for every pipeline being made, however long (where the title's \
             watchdog is fed)"
        );
        on
    })
}

/// The title's watchdog heartbeat (0: not known for this build).
static HEARTBEAT: AtomicUsize = AtomicUsize::new(0);

/// The title's watchdog heartbeat is at `at` (`larp_loader::watchdog_heartbeat`).
pub(crate) fn feed_watchdog_at(at: usize) {
    HEARTBEAT.store(at, Ordering::Relaxed);
    feeder();
}

/// Whether the watchdog is fed for the whole run and not only while a title
/// thread waits for a pipeline: with GPU-based validation on
/// (`LARP_D3D12_GBV` with the debug layer; [`crate::host::d3d12_gbv_on`]). Validation
/// patches every shader, a pipeline's first use then takes a third of a
/// second to a second with no title thread in [`wait_for`], and the
/// world's first frame outlasts the watchdog's 30 seconds (one run
/// was ended by the watchdog). A frame's time under validation
/// says nothing the watchdog should judge.
fn feeds_always() -> bool {
    crate::host::d3d12_gbv_on()
}

/// Title threads waiting in [`wait_for`] now.
static IN_WAIT: AtomicU64 = AtomicU64::new(0);

/// A stretch of time in which title threads waited for pipelines
/// ([`wait_for`]), from the first wait to the last one's end with less
/// than a second between waits.
struct Episode {
    began: Instant,
    frame: u64,
    /// Library loads and compiles so far when it began, and those made by
    /// title threads ([`MADE_HERE`]).
    made: u64,
    here: u64,
    waits: u64,
    longest: Duration,
    /// When the last wait ended (`None` while one is under way).
    ended: Option<Instant>,
    /// When it was last said while under way ([`tell_episode`]).
    told: Option<Instant>,
}

static EPISODE: Mutex<Option<Episode>> = Mutex::new(None);

/// Library loads and compiles so far.
fn made_so_far() -> u64 {
    super::blobs::MADE.load(Ordering::Relaxed) + super::blobs::LOADED.load(Ordering::Relaxed)
}

/// Episodes under a second, and their milliseconds (said in the
/// "host pipelines: all made" line).
static SHORT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Waits for `p` until it is made: on this thread if no worker has taken
/// it, else until the worker is done. The watchdog is fed meanwhile
/// ([`feeder`]).
///
/// A compute pipeline is made here too, not put at the front of the queue
/// for a worker: in one cold run a thread that waited hid the title's next
/// dispatch, so one pipeline was made at a time (240 compute
/// pipelines, one or two in flight, 7 of the 8 workers idle). With every
/// pipeline queued at creation ([`created`]) the workers are all busy, and
/// a pipeline put at the front waited for one of them to come free; made
/// here, the title's next need is a compiler of its own beside the
/// workers. (The budgeted waits leave compute to the workers: a compile
/// can take many seconds, and those waits can end.)
fn wait_for(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait until made");
    let _spike_pso = crate::host::spike_diag_timer_pso_sync();
    feeder();
    if IN_WAIT.fetch_add(1, Ordering::Relaxed) == 0 {
        let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
        match episode.as_mut() {
            Some(e) => e.ended = None,
            None => {
                *episode = Some(Episode {
                    began: Instant::now(),
                    frame,
                    made: made_so_far(),
                    here: MADE_HERE.load(Ordering::Relaxed),
                    waits: 0,
                    longest: Duration::ZERO,
                    ended: None,
                    told: None,
                })
            }
        }
    }
    let started = Instant::now();
    let here = claim(p);
    if here {
        let _noted = crate::stall::doing(crate::stall::Doing::PipelineMake, frame);
        make_here(p);
    } else {
        let _noted = crate::stall::doing(crate::stall::Doing::PipelineWait, frame);
        boost_maker(p);
        let (lock, done) = &DONE;
        let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut said = Duration::from_secs(60);
        while p.made.get().is_none() {
            held = done.wait_timeout(held, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
            if started.elapsed() >= said {
                said *= 2;
                tracing::warn!(
                    s = started.elapsed().as_secs(),
                    being_made = waiting(),
                    shaders = ?p.shaders,
                    "pipeline: a draw or dispatch is still waiting for it"
                );
            }
        }
    }
    let waited = started.elapsed();
    log_pipeline_stall(p, waited, here, frame);
    if long_in_play(waited, holding_input()) {
        // Said for the first 16 and then at each power of two: which pipeline
        // a frame of the world stood for, and whether this thread made it.
        static SAID: AtomicU64 = AtomicU64::new(0);
        let nth = SAID.fetch_add(1, Ordering::Relaxed) + 1;
        if nth <= 16 || nth.is_power_of_two() {
            tracing::info!(
                ms = waited.as_millis() as u64,
                made_by_this_thread = here,
                compute = p.computes(),
                lasting = p.lasting(),
                shaders = ?p.shaders,
                nth,
                "pipeline: a draw or dispatch waited for its pipeline in play"
            );
        }
    }
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = episode.as_mut() {
        e.waits += 1;
        e.longest = e.longest.max(waited);
        if IN_WAIT.fetch_sub(1, Ordering::Relaxed) == 1 {
            e.ended = Some(Instant::now());
        }
    } else {
        IN_WAIT.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A wait for a pipeline long enough to be seen as a hitch.
const LONG_WAIT: Duration = Duration::from_millis(250);

/// Whether a wait of `waited` is said in the log ([`wait_for`]): a long one
/// once the title has its input (while it is held at its menu every draw
/// waits for the pipelines being made, and the count across the top says so).
fn long_in_play(waited: Duration, holding: bool) -> bool {
    !holding && waited >= LONG_WAIT
}

/// Ends the episode if no wait is under way and the last ended a second
/// ago or more: said in a line if it took a second or more.
fn end_episode() {
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(e) = episode.as_ref() else { return };
    let Some(ended) = e.ended else { return };
    if IN_WAIT.load(Ordering::Relaxed) != 0 || ended.elapsed() < Duration::from_secs(1) {
        return;
    }
    let took = ended.duration_since(e.began);
    if took >= Duration::from_secs(1) {
        tracing::debug!(
            frames_begun_meanwhile = crate::frame::current().saturating_sub(e.frame),
            first_frame = e.frame,
            s = format_args!("{:.1}", took.as_secs_f64()),
            pipelines_made_meanwhile = made_so_far().saturating_sub(e.made),
            made_by_title_threads = MADE_HERE.load(Ordering::Relaxed).saturating_sub(e.here),
            waits = e.waits,
            longest_s = format_args!("{:.1}", e.longest.as_secs_f64()),
            still_being_made = waiting(),
            "pipelines: title threads waited for pipelines being made"
        );
    } else {
        SHORT[0].fetch_add(1, Ordering::Relaxed);
        SHORT[1].fetch_add(took.as_millis() as u64, Ordering::Relaxed);
    }
    *episode = None;
}

/// Says an episode under way every 30 s (its end is said by
/// [`end_episode`]; in one run it never ended, and no single wait reached
/// the minute that [`wait_for`] warns at): how long so far, the pipelines
/// made meanwhile (by anyone: loaded or compiled), and who is making what.
fn tell_episode() {
    const EVERY: Duration = Duration::from_secs(30);
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(e) = episode.as_mut() else { return };
    if e.told.unwrap_or(e.began).elapsed() < EVERY {
        return;
    }
    e.told = Some(Instant::now());
    let workers = WORKERS.load(Ordering::Relaxed);
    let busy = BUSY.load(Ordering::Relaxed);
    tracing::debug!(
        s = e.began.elapsed().as_secs(),
        first_frame = e.frame,
        frames_begun_meanwhile = crate::frame::current().saturating_sub(e.frame),
        pipelines_made_meanwhile = made_so_far().saturating_sub(e.made),
        made_by_title_threads = MADE_HERE.load(Ordering::Relaxed).saturating_sub(e.here),
        waits_ended = e.waits,
        title_threads_waiting = IN_WAIT.load(Ordering::Relaxed),
        title_threads_making = HERE_NOW.load(Ordering::Relaxed),
        workers_making = busy,
        workers_idle = workers.saturating_sub(busy),
        being_made = waiting(),
        "pipelines: title threads are waiting for pipelines being made (every 30 s while it lasts)"
    );
}

/// Starts, once, the thread that feeds the title's watchdog twice a second
/// while pipelines are queued or being made ([`WAITING`]) or a title thread
/// waits for one, or all the time ([`feeds_always`]) (its heartbeat changes,
/// as when the title advances: the watchdog ends the title after 30 seconds
/// without a change), and ends the wait episodes ([`end_episode`]).
///
/// While the queue is not empty, and not only while a title thread waits
/// in here: at its start the title maps its memory pool for some hundred
/// frames' worth of time without ending a frame, in no call of ours, and
/// that stretch grows with what the workers compile beside it (2.3 s with
/// every pipeline loaded from its blob in one run; with the blobs refused
/// and compiled anew, 88 s in another, and three more were ended by
/// the watchdog 30 s into it with no wait of ours under way).
static FEEDER_STARTED: AtomicBool = AtomicBool::new(false);

#[inline]
fn feeder() {
    if crate::etw_submit_opt_enabled() && FEEDER_STARTED.load(Ordering::Relaxed) {
        return;
    }
    feeder_cold();
}

#[cold]
#[inline(never)]
fn feeder_cold() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        FEEDER_STARTED.store(true, Ordering::Relaxed);
        let spawned = std::thread::Builder::new().name("larp-watchdog-feed".into()).spawn(|| {
            let mut fed = false;
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let at = HEARTBEAT.load(Ordering::Relaxed);
                if at != 0
                    && (WAITING.load(Ordering::Relaxed) != 0
                        || IN_WAIT.load(Ordering::Relaxed) != 0
                        || AT_PHASES.load(Ordering::Relaxed)
                        || feeds_always())
                {
                    // SAFETY: the heartbeat of this build of the title
                    // (`larp_loader::watchdog_heartbeat`), an aligned
                    // 8-byte value in its mapped data; the title only
                    // stores times there and compares them.
                    unsafe { (*(at as *const AtomicU64)).fetch_add(1, Ordering::Relaxed) };
                    FEEDS.fetch_add(1, Ordering::Relaxed);
                    if !fed {
                        fed = true;
                        if feeds_always() {
                            tracing::info!("title's watchdog: fed for the whole run (GPU-based validation is on)");
                        } else {
                            tracing::info!("title's watchdog: fed while pipelines are being made");
                        }
                    }
                }
                end_episode();
                tell_episode();
            }
        });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "title's watchdog: no thread to feed it");
        }
    });
}

/// Times the watchdog was fed ([`feeder`]).
static FEEDS: AtomicU64 = AtomicU64::new(0);

/// The waits past the frame's budget ([`wait_lasting`]) go only to work
/// the title asks for once (as first made they did not):
///
/// - Only in the frame a pipeline is first asked for. A program the title
///   runs every frame asks again in the next one and loses one frame's
///   output; one it runs once has no next frame. At world entry in one cold run
///   753 pipelines' lasting work and 562 others
///   were dropped in one frame; "made after drops" showed most of them
///   running every frame (CS_ComputeImposterTransform: 16,294 dispatches
///   dropped over 54 frames), and 15 of the 17 waits were lost, at
///   4 s a frame, until the 60 s the run had were gone.
/// - The pipeline waited for goes to the front of the queue: it waited
///   behind the 1,145 asked for before it, which a 4 s wait cannot outlast.
/// - In place of 60 s per run: waits bank a quarter of the time that
///   passes, up to this, so later once-work (a character baked as it
///   streams in) still finds some, and frames are held for no more than a
///   quarter of any long stretch.
const LASTING_BANK: Duration = Duration::from_secs(8);

/// Puts `p`, asked for and not taken by a worker yet, at the front of the queue.
fn bump(p: &Arc<Pending>) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if p.queue_state.load(Ordering::Relaxed) == REQUESTED {
        // The entry further back is passed over once a worker has taken it.
        queue.requested.push_front(p.clone());
    }
}

/// A draw or dispatch keeps what it would write when its pipeline is still
/// being made:
///
/// - A graphics pipeline no worker has taken yet is made by the title's
///   thread that waits for it, within the frame's wait ([`wait`]), not
///   behind the queued ones. In one run the workers were
///   at the compute programs a change had made new (1,757 queued), and the
///   decoration bake's first draw (`PS_BakeDecorations`) waited
///   its 500 ms for one of them to come free and was dropped: its pipeline
///   was made 0.8 s after its first bind, the driver's part in 11 ms.
///   Graphics pipelines took a driver at most 2.1 s in those runs
///   (90% under 0.45 s); compute pipelines up to 14 s (90% under 2.6 s),
///   and are left to the workers.
/// - A draw or dispatch whose loss lasts ([`Pending::lasting`]) waits on
///   past the frame's wait ([`wait_lasting`]).
///
/// Takes `p` from the queue for the calling thread to make, if it is queued
/// and no worker has taken it ([`Queue::pop`] passes it over then); whether
/// it did.
fn claim(p: &Pending) -> bool {
    let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let state = p.queue_state.load(Ordering::Relaxed);
    if state != QUEUED && state != HOT_COMPUTE_QUEUED && state != REQUESTED {
        return false;
    }
    p.queue_state.store(MAKING, Ordering::Relaxed);
    true
}

/// Makes `p` on this thread ([`claim`]ed): counted as a worker counts it,
/// and the last one made says the queue ran out as a worker would (in one run
/// title threads made the last ones of world entry, and the "all
/// made" line after it never came).
fn make_here(p: &Pending) {
    HERE_NOW.fetch_add(1, Ordering::Relaxed);
    p.make();
    HERE_NOW.fetch_sub(1, Ordering::Relaxed);
    MADE_HERE.fetch_add(1, Ordering::Relaxed);
    finished();
}

/// Pipelines made by the title's threads that waited for them ([`claim`]).
static MADE_HERE: AtomicU64 = AtomicU64::new(0);
/// Title threads making a pipeline now ([`make_here`]), workers making one
/// now, and workers started ([`workers`]).
static HERE_NOW: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicU64 = AtomicU64::new(0);
static WORKERS: AtomicU64 = AtomicU64::new(0);

/// Pipelines being made now, by workers and by title threads.
pub(crate) fn making_now() -> u64 {
    BUSY.load(Ordering::Relaxed) + HERE_NOW.load(Ordering::Relaxed)
}

/// What all of a frame's waits past its budget may take ([`wait_lasting`]).
const LASTING_FRAME: Duration = Duration::from_secs(4);

/// Waits on for `p` after the frame's budget ([`wait`]) when what its draw
/// or dispatch writes would be lost for good: up to [`LASTING_FRAME`] for
/// all of a frame's such waits together, and what is banked
/// ([`LASTING_BANK`]), so no frame is held anywhere near the title's watchdog (about 30 s
/// without its main thread advancing, `larp-loader` `hooks`). A compute
/// pipeline is waited for, not made here: one can take a driver many
/// seconds, and a wait can end.
fn wait_lasting(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait past the frame's budget");
    /// The frame `frame_spent` is of; what was taken of it; what is
    /// banked ([`LASTING_BANK`]) and when that was last counted.
    struct Spent {
        frame: u64,
        frame_spent: Duration,
        bank: Option<(Duration, Instant)>,
    }
    static SPENT: Mutex<Spent> = Mutex::new(Spent {
        frame: u64::MAX,
        frame_spent: Duration::ZERO,
        bank: None,
    });
    let left = {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.frame != frame {
            (spent.frame, spent.frame_spent) = (frame, Duration::ZERO);
        }
        let now = Instant::now();
        let (banked, at) = spent.bank.unwrap_or((LASTING_BANK, now));
        let room = (banked + now.duration_since(at) / 4).min(LASTING_BANK);
        spent.bank = Some((room, now));
        let left = LASTING_FRAME.saturating_sub(spent.frame_spent).min(room);
        spent.frame_spent += left;
        if let Some((banked, _)) = spent.bank.as_mut() {
            *banked = banked.saturating_sub(left);
        }
        left
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    let here = !p.computes() && claim(p);
    if here {
        make_here(p);
    } else {
        bump(p);
        until_made(p, left);
    }
    let elapsed = started.elapsed();
    log_pipeline_stall(p, elapsed, here, frame);
    let waited = elapsed.min(left);
    {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.frame == frame {
            spent.frame_spent = spent.frame_spent.saturating_sub(left - waited);
        }
        if let Some((banked, _)) = spent.bank.as_mut() {
            *banked = (*banked + (left - waited)).min(LASTING_BANK);
        }
    }
    let kept = p.made.get().is_some();
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        tracing::debug!(
            frame,
            ms = waited.as_millis() as u64,
            kept,
            "pipeline: a draw or dispatch whose loss would last waited for it past the frame's budget (the first)"
        );
    });
    KEPT[usize::from(!kept)].fetch_add(1, Ordering::Relaxed);
    KEPT_MS.fetch_add(waited.as_millis() as u64, Ordering::Relaxed);
}

/// Waits past the frames' budgets ([`wait_lasting`]) that ended with the
/// pipeline made, and those that did not; and their milliseconds.
static KEPT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static KEPT_MS: AtomicU64 = AtomicU64::new(0);

/// Waits until `p` is made or `left` has passed.
fn until_made(p: &Pending, left: Duration) {
    let started = Instant::now();
    boost_maker(p);
    let (lock, done) = &DONE;
    let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
    while p.made.get().is_none() {
        let rest = left.saturating_sub(started.elapsed());
        if rest.is_zero() {
            break;
        }
        held = done.wait_timeout(held, rest).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// The key of the quad mask variant of the pipeline with `key`.
fn quad_key(key: &str) -> String {
    blake3::hash(format!("{key} quad mask").as_bytes()).to_hex()[..32].to_owned()
}

/// Title pipelines by key: the title's creation of one the list named
/// gets the one queued or made already, and so does a second creation of
/// the same.
static SHARED: Mutex<Option<HashMap<String, Arc<Pending>>>> = Mutex::new(None);

/// The one pipeline with `p`'s key.
pub(crate) fn shared(p: Pending) -> Arc<Pending> {
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.get_or_insert_with(HashMap::new).entry(p.key.clone()).or_insert_with(|| Arc::new(p)).clone()
}

/// `LARP_SKIP_STARTUP_WAIT=1`: skip menu input hold, startup PSO pre-queueing,
/// and `wait_until_all_made()`, so on-demand `ready()` compiles only active
/// pipelines with zero dropped draws.
fn skip_startup_wait() -> bool {
    if precompile() { return false; }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_SKIP_STARTUP_WAIT").ok().as_deref() == Some("1"))
}

fn skip_wait_queue_all_blobs() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_SKIP_WAIT_QUEUE_ALL_BLOBS").ok().as_deref() == Some("1"))
}

/// Hold at startup for the pipelines recorded by real draws and dispatches.
/// Use the same catalog and cache as full prewarm, with on-demand fallback.
fn active_startup_wait() -> bool {
    if precompile() { return false; }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_ACTIVE_STARTUP_WAIT").is_some_and(|v| v == "1"))
}

/// Also prepare recorded compute recipes that already have native blobs.
/// A scene can dispatch a different compute variant on the same camera route.
fn active_startup_cached_compute() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_ACTIVE_STARTUP_CACHED_COMPUTE").is_some_and(|v| v == "1"))
}

fn active_startup_priority(key: &str, compute: bool) -> Option<u8> {
    if compute {
        if super::created::is_hot_compute(key) {
            Some(HOT_COMPUTE_QUEUED)
        } else if active_startup_cached_compute() && super::blobs::has_on_disk(key) {
            Some(QUEUED)
        } else {
            None
        }
    } else {
        drawn_before(key).then_some(QUEUED)
    }
}

/// Queue priority under `LARP_SKIP_STARTUP_WAIT=1`, or `None` to skip background
/// preloading for cold startup pipelines (avoiding worker churn, RAM bloat, and
/// `E_ABORT` storms). By default only `hot_compute` + `drawn` pipelines are
/// queued at startup; all other cached blobs stay on disk and load on demand.
/// Set `LARP_SKIP_WAIT_QUEUE_ALL_BLOBS=1` to restore queueing all on-disk blobs.
#[inline]
fn skip_startup_wait_priority(
    compute: bool,
    is_hot_compute: bool,
    is_drawn: bool,
    has_on_disk: bool,
    keep_graphics: bool,
    queue_all_blobs: bool,
) -> Option<u8> {
    if compute {
        if is_hot_compute {
            Some(HOT_COMPUTE_QUEUED)
        } else if queue_all_blobs && has_on_disk {
            Some(QUEUED)
        } else {
            None
        }
    } else if is_drawn || (queue_all_blobs && keep_graphics && has_on_disk) {
        Some(QUEUED)
    } else {
        None
    }
}

/// Hands `p` to the workers unless it is queued or made, or one of its
/// shaders is skipped (`LARP_SKIP_PIPELINES`).
fn queue(p: &Arc<Pending>) {
    if skip_startup_wait() {
        let queue_all = skip_wait_queue_all_blobs();
        static LOGGED: std::sync::Once = std::sync::Once::new();
        LOGGED.call_once(|| {
            tracing::info!(
                drawn_known = drawn_known_count(),
                hot_compute_known = super::created::hot_compute_count(),
                cached_blobs_known = super::blobs::cached_key_count(),
                queue_all_blobs = queue_all,
                "skip_startup_wait: queueing only hot_compute/drawn pipelines in background (cold cached blobs load on demand)"
            );
        });
        if p.warmed.load(Ordering::Relaxed)
            || super::skipped_shader(&p.shaders).is_some()
            || p.shaders.is_empty()
        {
            return;
        }
        let compute = p.computes();
        let prio = skip_startup_wait_priority(
            compute,
            compute && super::created::is_hot_compute(&p.key),
            !compute && drawn_before(&p.key),
            super::blobs::has_on_disk(&p.key),
            keep_graphics_pipelines(),
            queue_all,
        );
        if let Some(prio) = prio {
            start(p, prio);
        }
        return;
    }
    if active_startup_wait() {
        if !p.warmed.load(Ordering::Relaxed)
            && super::skipped_shader(&p.shaders).is_none()
            && !p.shaders.is_empty()
            && let Some(priority) = active_startup_priority(&p.key, p.computes())
        {
            start(p, priority);
        }
        return;
    }
    // One made and released already has its blob: its first draw makes it.
    if p.warmed.load(Ordering::Relaxed) {
        return;
    }
    if super::skipped_shader(&p.shaders).is_none() && !p.shaders.is_empty() {
        let prio = if p.computes() && super::created::is_hot_compute(&p.key) {
            HOT_COMPUTE_QUEUED
        } else {
            QUEUED
        };
        start(p, prio);
    }
}

/// Prewarm only known pairs of effect programs. In particular the same pixel
/// family also occurs on unrelated transforms. A name selects work, never
/// a cache entry. The exact base recipe still determines the quad key.
fn effect_quad_programs(stage: &str, first: &[u8], pixel: &[u8]) -> bool {
    use crate::cullfirst::{bare, program_name};
    match (stage, program_name(pixel).map(bare)) {
        ("vertex", Some("PS_VfxVBuffer")) => matches!(
            program_name(first).map(bare),
            Some("VS_TransformSkin_VfxVBuffer" | "VS_Transform_VfxVBuffer" | "VS_TransformPreSkin_VfxVBuffer")
        ),
        ("vertex", Some("PS_VfxVBuffer_AlphaClip")) => matches!(
            program_name(first).map(bare),
            Some("VS_Transform_VfxVBuffer_AlphaClip" | "VS_TransformSkin_VfxVBuffer_AlphaClip")
        ),
        ("vertex", Some("PS_PedVfxVBuffer_AlphaClip")) => matches!(
            program_name(first).map(bare),
            Some("VS_PedTransformSkin_VfxVBuffer_AlphaClip" | "VS_PedTransformPreSkin_VfxVBuffer_AlphaClip")
        ),
        ("mesh", Some("PS_DeferredPedTexturedNC_Packed")) =>
            program_name(first).map(bare) == Some("MSNC_VS_PedTransformSkinD_Packed"),
        ("mesh", Some("PS_DeferredPedTexturedNC")) =>
            program_name(first).map(bare) == Some("MSNC_VS_PedTransformSkinD"),
        ("mesh", Some("PS_DeferredTextured")) => {
            matches!(program_name(first).map(bare), Some("MSNC_VS_TransformSkinD" | "MS_VS_TransformD"))
        }
        ("mesh", Some("PS_PropFoliageDeferredLod_AlphaClip_Fire")) => {
            program_name(first).map(bare) == Some("MS_VS_PropFoliageDeferredLodFire")
        }
        ("mesh", Some("PS_PropFoliageDeferred_AlphaClip_FireNC")) => matches!(
            program_name(first).map(bare),
            Some("MS_VS_PropFoliageDeferredFire" | "MSNC_VS_PropFoliageSkinDeferredFire")
        ),
        _ => false,
    }
}

// Debris and pedestrian alpha passes share names with unrelated materials.
fn debris_quad(stage: &str, first: &str, pixel: &str) -> bool {
    stage == "mesh" && matches!((first, pixel),
        ("6b21ace6e559fae0", "c25e7a8a60f37d2c")
        | ("a26422c01dcf5612", "5436c45060d74ebe" | "6a3a8d3fe52b4eab")
        | ("244ca58c13650317", "97175c2c1a214a2f" | "73644c6a0b7b5b35")
        | ("41b1fbed3ee9b8ff", "c51614f3ef3daea4")
    )
}

fn startup_graphics(p: &Pending) -> bool {
    static BASES: OnceLock<std::collections::HashSet<String>> = OnceLock::new();
    BASES.get_or_init(super::created::quads).contains(&p.key)
        || matches!(p.shaders.as_slice(), [first, pixel] if pixel.stage == "pixel" && (
            debris_quad(first.stage, &first.hash, &pixel.hash)
            || effect_quad_programs(first.stage, &first.container, &pixel.container)
            || matches!(crate::cullfirst::program_name(&first.container).map(crate::cullfirst::bare),
                Some("MSNC_VS_PedTransformSkinD" | "MSNC_VS_PedTransformSkinD_Packed"))
            || matches!(crate::cullfirst::program_name(&pixel.container).map(crate::cullfirst::bare),
                Some("PS_Textured_Eight" | "PS_PedTextured_Eight_Decals"))
        ))
}

fn prewarm_effect_quads() -> bool {
    if precompile() { return true; }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_PREWARM_EFFECT_QUADS").is_none_or(|s| s == "1"))
}

/// Include selected variants even with the active-list filter. The shared
/// queue serializes the listed recipe, live creation and any racing first draw.
/// Only an actual draw updates quad-pipelines.txt and drawn-pipelines.txt.
fn queue_effect_quad(base: &Arc<Pending>) {
    if super::skipped_shader(&base.shaders).is_some() {
        return;
    }
    let quad = shared(Pending::quad_of(base));
    if !quad.warmed.load(Ordering::Relaxed) {
        start(&quad, QUEUED);
    }
}

/// At the title's creation of a pipeline: the one with its key, queued for
/// the workers. The first creation starts the listed ones ([`listed`]).
pub(crate) fn created(p: Pending) -> Arc<Pending> {
    static LISTED: std::sync::Once = std::sync::Once::new();
    LISTED.call_once(listed);
    CREATED[usize::from(p.computes())].fetch_add(1, Ordering::Relaxed);
    let p = shared(p);
    queue(&p);
    if prewarm_effect_quads() && !skip_startup_wait() && p.graphics.is_some()
        && let [first, pixel] = p.shaders.as_slice()
        && pixel.stage == "pixel"
        && (debris_quad(first.stage, &first.hash, &pixel.hash)
            || effect_quad_programs(first.stage, &first.container, &pixel.container))
    {
        queue_effect_quad(&p);
    }
    p
}

/// Queues every pipeline the list of earlier runs names
/// (`super::created`), on a thread of its own, and starts the progress
/// ([`progress`]). The title creates its first pipelines in its first
/// seconds, before its menu; from then the workers have the whole set, the
/// second batch included, which the title itself creates only when its
/// world loads.
///
/// Prewarm quad mask variants ([`Pending::quad_of`]) for previous requests
/// and selected effect families. Many pipelines share render targets
/// with fading draws but never use the mask. A first request for a new
/// variant is handled by [`ready`], including its usual cache lookup.
fn listed() {
    if skip_startup_wait() {
        LISTED_QUEUED.store(true, Ordering::Relaxed);
        return;
    }
    HOLD.store(true, Ordering::Relaxed);
    let spawned = std::thread::Builder::new().name("larp-pipelines-listed".into()).spawn(|| {
        let began = Instant::now();
        super::manifest::load();
        let active_only = active_startup_wait();
        let skip_recipes = !precompile() && !active_only && !keep_graphics_pipelines() && super::manifest::skip_unrequested_recipes();
        let bytes = super::created::container_bytes();
        let mut stored = super::created::ListedShaders::new(&bytes);
        let with_variant = super::created::quads();
        let effects = prewarm_effect_quads();
        let mut extra_effect_quads = 0u64;
        let mut single_target_candidates = 0u64;
        let [mut queued, mut cached_compute, mut variants, mut without_shader, mut recipes_skipped] = [0u64; 5];
        super::created::visit_list(|listed| {
            let graphics = listed.graphics();
            let effect = effects && graphics.is_some()
                && matches!(listed.shaders.as_slice(), [(stage, first), ("pixel", pixel)]
                    if debris_quad(stage, first, pixel)
                        || effect_quad_programs(stage, stored.container(first), stored.container(pixel)));
            let mut want_variant = false;
            let compute = matches!(listed.shaders.as_slice(), [("compute", _)]);
            if active_only {
                let key = key_of(listed.shaders.iter().map(|(stage, hash)| (*stage, hash.as_str())), graphics.as_deref());
                want_variant = graphics.is_some() && with_variant.contains(&key) && drawn_before(&quad_key(&key));
                if !effect && active_startup_priority(&key, compute).is_none() && !want_variant {
                    return;
                }
            } else if skip_recipes && !effect && !compute && graphics.is_some() {
                let key = key_of(listed.shaders.iter().map(|(stage, hash)| (*stage, hash.as_str())), graphics.as_deref());
                // Keep every historically drawn graphics pipeline and every
                // quad base. A live creation still goes through shared(),
                // queue() and ready(), even if its catalog recipe was skipped.
                if !drawn_before(&key) && !with_variant.contains(&key) && super::manifest::has_blob(&key) {
                    recipes_skipped += 1;
                    return;
                }
            }
            let shaders: Option<Vec<Arc<Shader>>> = listed
                .shaders
                .iter()
                .map(|(stage, hash)| stored.resolve(stage, hash))
                .collect();
            let Some(shaders) = shaders else {
                without_shader += 1;
                return;
            };
            let p = shared(Pending::new(shaders, graphics));
            let priority = active_only.then(|| active_startup_priority(&p.key, p.computes())).flatten();
            if !active_only || priority.is_some() {
                queue(&p);
                queued += 1;
                cached_compute += u64::from(p.computes() && priority == Some(QUEUED));
            }
            // Translucent impacts can switch to two source colors and
            // a partial sample mask on the same draw. Match the original
            // one-target state exactly, including the target format.
            if precompile()
                && let [mesh, pixel] = p.shaders.as_slice()
                && mesh.stage == "mesh" && pixel.stage == "pixel"
                && crate::cullfirst::program_name(&pixel.container).map(crate::cullfirst::bare) == Some("PS_Textured_Eight")
                && matches!(crate::cullfirst::program_name(&mesh.container).map(crate::cullfirst::bare),
                    Some("MSNC_VS_TransformSkin" | "MS_VS_Transform"))
                && key_of(std::iter::empty(), p.graphics.as_deref()) == "fe9491d6162b80d8abafaa09702551d3"
                && let Some(mut target) = listed.graphics()
            {
                target.dual_source_blend();
                let dual = shared(Pending::new(p.shaders.clone(), Some(target)));
                queue(&dual);
                queue_effect_quad(&dual);
            }
            // The single-target pass can first appear during a collision.
            // Predict from effects, prior draws and both skinned pedestrian variants,
            // including packed meshes the title requests before drawing.
            // shared() and queue() coalesce predictions with catalog entries.
            if precompile()
                && let [mesh, pixel] = p.shaders.as_slice()
                && mesh.stage == "mesh" && pixel.stage == "pixel"
                && (effect || with_variant.contains(p.key()) || drawn_before(p.key()) || matches!(
                    crate::cullfirst::program_name(&mesh.container).map(crate::cullfirst::bare),
                    Some("MSNC_VS_PedTransformSkinD" | "MSNC_VS_PedTransformSkinD_Packed")
                ))
                && let Some(mut target) = listed.graphics()
                && target.single_target_mesh()
            {
                let variant = shared(Pending::new(p.shaders.clone(), Some(target)));
                queue(&variant);
                // A single-target draw can also request a partial sample mask.
                // Queue the combination before its base appears in the catalog.
                if effect || with_variant.contains(p.key()) {
                    queue_effect_quad(&variant);
                    variants += 1;
                }
                single_target_candidates += 1;
            }
            if want_variant || (!active_only && p.graphics.is_some() && with_variant.contains(p.key())) {
                queue(&shared(Pending::quad_of(&p)));
                variants += 1;
            } else if effect {
                queue_effect_quad(&p);
                extra_effect_quads += 1;
                variants += 1;
            }
        });
        tracing::info!(
            active_only,
            listed = queued + without_shader + recipes_skipped,
            queued,
            recipes_skipped,
            cached_compute,
            quad_mask_variants = variants,
            extra_effect_quads,
            single_target_candidates,
            without_a_stored_shader = without_shader,
            ms = began.elapsed().as_millis() as u64,
            "pipelines: those of the title's creations in earlier runs are queued"
        );
        LISTED_QUEUED.store(true, Ordering::Relaxed);
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "pipelines: no thread to queue the listed ones");
        LISTED_QUEUED.store(true, Ordering::Relaxed);
    }
    progress();
}

/// Whether [`listed`] has queued all it had.
static LISTED_QUEUED: AtomicBool = AtomicBool::new(false);

/// Whether the title is kept at its menu ([`holding_input`]).
static HOLD: AtomicBool = AtomicBool::new(false);

/// Limit the number of new native PSOs in flight when startup compilers
/// consume the available physical memory. Already claimed work may finish.
static STARTUP_WORKER_LIMIT: AtomicUsize = AtomicUsize::new(usize::MAX);

fn startup_memory_worker_limit(available: Option<u64>, prior: usize) -> usize {
    const MIB: u64 = 1 << 20;
    match available.map(|bytes| bytes / MIB) {
        Some(0..=767) => 2,
        Some(768..=1791) if prior > 4 => 4,
        Some(768..=1279) if prior == 2 => 2,
        Some(768..=3071) if prior <= 4 => 4,
        _ => usize::MAX,
    }
}

fn sample_startup_worker_limit(holding: bool) {
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("LARP_PSO_STARTUP_MEMORY_LIMIT")
        .map_or_else(|| warmup() == Warmup::Compact, |value| value == "1")) {
        return;
    }
    let prior = STARTUP_WORKER_LIMIT.load(Ordering::Relaxed);
    let limit = if holding {
        startup_memory_worker_limit(crate::host::available_physical_ram(), prior)
    } else {
        usize::MAX
    };
    if prior != limit {
        let queue = QUEUE.lock().unwrap_or_else(|error| error.into_inner());
        STARTUP_WORKER_LIMIT.store(limit, Ordering::Relaxed);
        AVAILABLE.notify_all();
        drop(queue);
        let limit = (limit != usize::MAX).then_some(limit);
        tracing::info!(?limit, "pipelines: startup worker limit changed");
    }
}

/// Whether the title gets no input yet: from its first creation of a
/// pipeline until the workers' queue has been empty for [`HOLD_EMPTY`]
/// with the listed pipelines queued. The title's menu shows and its world
/// does not start; the menu's own first batch is created within 4 s of
/// the first creation (58,003 graphics pipelines), far
/// faster than the workers make it, so a queue that long empty has no
/// more coming before a button is pressed. Held once: the pipelines the title creates
/// later (the second batch of a first run, with no list; tens in play)
/// are made beside the title.
pub fn holding_input() -> bool {
    HOLD.load(Ordering::Relaxed)
}

const HOLD_EMPTY: Duration = Duration::from_secs(3);

/// Whether the title stands in [`wait_until_all_made`] (its watchdog is
/// fed meanwhile, [`feeder`]).
static AT_PHASES: AtomicBool = AtomicBool::new(false);

/// Returns when no pipeline is queued or being made: called on the
/// title's thread where the title itself waits for all its pipeline jobs,
/// at the end of the routine that builds its render phases
/// (`frame_render_phases_create`).
/// That routine's constructors create the
/// title's second batch, some 23,500 pipelines, after the start is
/// pressed, and then wait with no limit for the console's compiles; here
/// a creation returns at once, so that wait is over at once and the world
/// started 23 s later with the batch still being made. In a run whose
/// list named the batch ([`listed`]) the queue is empty by then, and this
/// returns at once; in a first run the title stands on its loading screen
/// until the batch is made, the count at the top ([`progress`]).
fn trim_after_prewarm_enabled() -> bool {
    !std::env::var_os("LARP_TRIM_AFTER_PREWARM").is_some_and(|mode| mode == "0")
}

/// Safe post-trim SEH page touch of Xbox `xmem` (`regions`, `pager`,
/// `titleviews`), `TITLE_IMAGE_BASE`, and `MEM_IMAGE` executables/DLLs.
const fn trim_keep_xmem_enabled() -> bool {
    true
}

const fn trim_keep_private_enabled() -> bool {
    true
}

const fn trim_keep_private_ro_opt_enabled() -> bool {
    false
}

const fn trim_keep_private_max_mb() -> u64 {
    28_000
}

unsafe extern "C" {
    fn larp_seh_touch_pages(base: *const std::ffi::c_void, len: usize) -> usize;
}

/// SEH-guarded 4 KiB-stride read-only page toucher (`d3d12ma/shim.cpp`).
/// Faults Standby pages back into hardware PTEs (`after_ws_mb ~ 12 GB`) while
/// remaining 100% immune to TOCTOU `0xc0000005` faults if another thread
/// concurrently decommits or unmaps a page.
#[inline]
fn seh_touch_span(addr: usize, len: usize) -> u64 {
    if addr == 0 || len == 0 {
        return 0;
    }
    // SAFETY: `larp_seh_touch_pages` performs read-only 4 KiB-stride volatile
    // byte reads inside an MSVC `__try / __except(EXCEPTION_EXECUTE_HANDLER)` block.
    unsafe { larp_seh_touch_pages(addr as *const std::ffi::c_void, len) as u64 }
}

#[inline]
fn is_readable_protect(protect: u32) -> bool {
    use windows_sys::Win32::System::Memory::{
        PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD,
        PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY,
    };
    if (protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0 {
        return false;
    }
    matches!(
        protect & 0xff,
        PAGE_READONLY
            | PAGE_READWRITE
            | PAGE_WRITECOPY
            | PAGE_EXECUTE_READ
            | PAGE_EXECUTE_READWRITE
            | PAGE_EXECUTE_WRITECOPY
    )
}

struct PrivateScanStats {
    private_rw_mb: u64,
    private_ro_mb: u64,
    private_wc_mb: u64,
    private_noaccess_mb: u64,
    mapped_mb: u64,
    image_mb: u64,
    touched_priv_mb: u64,
    touched_img_mb: u64,
}

/// Walks committed user-mode VA regions via `VirtualQuery`, returning a 1-line
/// boot breakdown. Uses MSVC SEH-guarded `larp_seh_touch_pages` (zero TOCTOU
/// `0xc0000005` crash) so Standby pages actually fault back into hardware PTEs.
fn scan_and_optionally_touch_private(
    exclude: &[(usize, usize)],
    touch_private_cap_bytes: u64,
    touch_images: bool,
    touch_private_ro: bool,
) -> PrivateScanStats {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_IMAGE, MEM_MAPPED, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, PAGE_READWRITE,
        PAGE_WRITECOMBINE, VirtualQuery,
    };

    const VA_START: usize = 0x1_0000;
    const VA_END: usize = 0x7FFF_FFFF_0000;

    let mut private_rw = 0u64;
    let mut private_ro = 0u64;
    let mut private_wc = 0u64;
    let mut private_noaccess = 0u64;
    let mut mapped = 0u64;
    let mut image = 0u64;
    let mut touched_priv = 0u64;
    let mut touched_img = 0u64;

    let mut cur = VA_START;
    while cur < VA_END {
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let queried = unsafe {
            VirtualQuery(
                cur as *const std::ffi::c_void,
                &mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if queried == 0 || mbi.RegionSize == 0 {
            break;
        }
        let base = mbi.BaseAddress as usize;
        let region_end = base.saturating_add(mbi.RegionSize).min(VA_END);
        if mbi.State == MEM_COMMIT {
            let sz = mbi.RegionSize as u64;
            match mbi.Type {
                MEM_PRIVATE => {
                    let is_wc = (mbi.Protect & PAGE_WRITECOMBINE) != 0;
                    let is_rw = mbi.Protect == PAGE_READWRITE;
                    let is_ro_readable = !is_rw && !is_wc && is_readable_protect(mbi.Protect);
                    if is_rw {
                        private_rw = private_rw.saturating_add(sz);
                    } else if is_wc {
                        private_wc = private_wc.saturating_add(sz);
                    } else if is_ro_readable {
                        private_ro = private_ro.saturating_add(sz);
                    } else {
                        private_noaccess = private_noaccess.saturating_add(sz);
                    }
                    if (is_rw || (touch_private_ro && is_ro_readable))
                        && touched_priv < touch_private_cap_bytes
                    {
                        // Touch sub-spans not overlapping `exclude` (sorted disjoint).
                        let mut pos = base;
                        let mut ex_idx = exclude.partition_point(|&(_, eb)| eb <= pos);
                        while pos < region_end && touched_priv < touch_private_cap_bytes {
                            let seg_end = if let Some(&(ea, eb)) = exclude.get(ex_idx) {
                                if ea >= region_end {
                                    region_end
                                } else if ea > pos {
                                    ea
                                } else {
                                    pos = pos.max(eb);
                                    ex_idx += 1;
                                    continue;
                                }
                            } else {
                                region_end
                            };
                            let remain = (touch_private_cap_bytes - touched_priv) as usize;
                            let span = seg_end.saturating_sub(pos).min(remain);
                            if span > 0 {
                                let done = seh_touch_span(pos, span);
                                touched_priv = touched_priv.saturating_add(done);
                            }
                            pos = seg_end;
                        }
                    }
                }
                MEM_MAPPED => mapped = mapped.saturating_add(sz),
                MEM_IMAGE => {
                    image = image.saturating_add(sz);
                    if touch_images && is_readable_protect(mbi.Protect) {
                        let span = region_end.saturating_sub(base);
                        if span > 0 {
                            let done = seh_touch_span(base, span);
                            touched_img = touched_img.saturating_add(done);
                        }
                    }
                }
                _ => {}
            }
        }
        if region_end <= cur {
            break;
        }
        cur = region_end;
    }
    PrivateScanStats {
        private_rw_mb: private_rw >> 20,
        private_ro_mb: private_ro >> 20,
        private_wc_mb: private_wc >> 20,
        private_noaccess_mb: private_noaccess >> 20,
        mapped_mb: mapped >> 20,
        image_mb: image >> 20,
        touched_priv_mb: touched_priv >> 20,
        touched_img_mb: touched_img >> 20,
    }
}

fn touch_committed_xmem() -> (u64, u64, u64, u64, u64) {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};

    let touch_span = |base: usize, len: usize| -> u64 {
        let end = base.saturating_add(len);
        let mut cur = base;
        let mut bytes = 0u64;
        while cur < end {
            let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            let queried = unsafe {
                VirtualQuery(
                    cur as *const std::ffi::c_void,
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if queried == 0 || mbi.RegionSize == 0 {
                break;
            }
            let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize).min(end);
            if mbi.State == MEM_COMMIT && is_readable_protect(mbi.Protect) {
                let chunk_start = cur.max(mbi.BaseAddress as usize);
                let chunk_len = region_end.saturating_sub(chunk_start);
                if chunk_len > 0 {
                    bytes = bytes.saturating_add(seh_touch_span(chunk_start, chunk_len));
                }
            }
            if region_end <= cur {
                break;
            }
            cur = region_end;
        }
        bytes
    };

    // 1. All committed readable CPU-accessible title XMemVirtualAlloc regions
    //    (excluding the GPU-only alias pool).
    let mut regions_bytes = 0u64;
    for (base, len) in crate::regions::cpu_ranges() {
        regions_bytes = regions_bytes.saturating_add(touch_span(base, len));
    }

    // 2. Pager arena (if active).
    let pager_bytes = if let Some((base, len)) = crate::pager::arena_range() {
        touch_span(base, len)
    } else {
        0
    };

    // 3. Mapped Xbox physical-page views (`titleviews::ranges()`, MEM_MAPPED
    //    owned by xmem — excludes NVIDIA driver MEM_MAPPED shader blobs).
    let mut titleviews_bytes = 0u64;
    for (base, len) in crate::titleviews::ranges() {
        titleviews_bytes = titleviews_bytes.saturating_add(touch_span(base, len));
    }

    // 4. Title PE image at 0x140000000 (.text/.rdata/.data/.bss), bounded strictly
    //    to the contiguous VirtualQuery AllocationBase (max 1 GiB safety cap).
    let mut image_bytes = 0u64;
    const TITLE_IMAGE_BASE: usize = 0x1_4000_0000;
    const MAX_IMAGE_SCAN: usize = 1 << 30;
    let mut head_mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let head_ok = unsafe {
        VirtualQuery(
            TITLE_IMAGE_BASE as *const std::ffi::c_void,
            &mut head_mbi,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    if head_ok != 0 && head_mbi.State == MEM_COMMIT && !head_mbi.AllocationBase.is_null() {
        let alloc_base = head_mbi.AllocationBase;
        let scan_end = (alloc_base as usize).saturating_add(MAX_IMAGE_SCAN);
        let mut cur = alloc_base as usize;
        while cur < scan_end {
            let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            let queried = unsafe {
                VirtualQuery(
                    cur as *const std::ffi::c_void,
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if queried == 0 || mbi.RegionSize == 0 || mbi.AllocationBase != alloc_base {
                break;
            }
            let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize).min(scan_end);
            if mbi.State == MEM_COMMIT && is_readable_protect(mbi.Protect) {
                let chunk_start = cur.max(mbi.BaseAddress as usize);
                let chunk_len = region_end.saturating_sub(chunk_start);
                if chunk_len > 0 {
                    image_bytes = image_bytes.saturating_add(seh_touch_span(chunk_start, chunk_len));
                }
            }
            if region_end <= cur {
                break;
            }
            cur = region_end;
        }
    }

    let total_bytes = regions_bytes
        .saturating_add(pager_bytes)
        .saturating_add(titleviews_bytes)
        .saturating_add(image_bytes);
    (
        total_bytes >> 20,
        regions_bytes >> 20,
        pager_bytes >> 20,
        titleviews_bytes >> 20,
        image_bytes >> 20,
    )
}

static ON_POST_PREWARM: OnceLock<fn()> = OnceLock::new();
static ON_PRE_TRIM: OnceLock<fn()> = OnceLock::new();

/// Registers a one-shot callback invoked right before post-prewarm working-set
/// trimming runs (used by `apps/larp` to call `mi_collect(true)` so freed
/// startup PSO-prewarm heaps return cleanly to Windows).
pub fn on_pre_trim(hook: fn()) {
    let _ = ON_PRE_TRIM.set(hook);
}

/// Registers a one-shot callback invoked right after post-prewarm working-set
/// trimming completes, for pages the runtime will need during gameplay.
pub fn on_post_prewarm(hook: fn()) {
    let _ = ON_POST_PREWARM.set(hook);
}

fn trim_working_set_once() {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        use windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx;
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let query_ws_mb = |proc| -> u64 {
            let mut pmc: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
            pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            // SAFETY: valid process handle and sized PROCESS_MEMORY_COUNTERS buffer.
            let ok = unsafe { K32GetProcessMemoryInfo(proc, &mut pmc, pmc.cb) };
            if ok != 0 { (pmc.WorkingSetSize as u64) >> 20 } else { 0 }
        };
        let began = Instant::now();
        if let Some(hook) = ON_PRE_TRIM.get() {
            hook();
        }
        let collect_ms = began.elapsed().as_millis() as u64;
        if !trim_after_prewarm_enabled() {
            let proc = unsafe { GetCurrentProcess() };
            let retained_mb = query_ws_mb(proc);
            tracing::info!(retained_mb, "LARP_TRIM_AFTER_PREWARM=0: retained the post-prewarm working set");
            return;
        }
        // SAFETY: trims dead startup prewarm pages to Standby List once before live 3D.
        let proc = unsafe { GetCurrentProcess() };
        let before_mb = query_ws_mb(proc);
        let selective = crate::drivercache::trim_after_pipelines();
        // Keep every title, image and private touch below. Skip eviction
        // of those same pages only when the driver trim proved sufficient.
        let ok = selective || unsafe { SetProcessWorkingSetSizeEx(proc, usize::MAX, usize::MAX, 0) } != 0;
        let after_mb = query_ws_mb(proc);
        let reclaim_ms = (began.elapsed().as_millis() as u64).saturating_sub(collect_ms);
        let keep_xmem = trim_keep_xmem_enabled();
        let mut xmem_mb = 0u64;
        if keep_xmem {
            let t0 = Instant::now();
            let (total_mb, regions_mb, pager_mb, titleviews_mb, title_image_mb) =
                touch_committed_xmem();
            xmem_mb = total_mb;
            let elapsed_ms = t0.elapsed().as_millis() as u64;
            let after_xmem_ws_mb = query_ws_mb(proc);
            tracing::info!(
                ok, selective, collect_ms, reclaim_ms,
                before_mb,
                after_mb,
                freed_mb = before_mb.saturating_sub(after_mb),
                xmem_mb = total_mb,
                regions_mb,
                pager_mb,
                titleviews_mb,
                title_image_mb,
                after_xmem_ws_mb,
                elapsed_ms,
                "LARP_TRIM_AFTER_PREWARM=1 + LARP_TRIM_KEEP_XMEM_OPT=1: trimmed prewarm WS and SEH-touched committed xmem"
            );
        } else {
            tracing::info!(
                ok,
                before_mb,
                after_mb,
                freed_mb = before_mb.saturating_sub(after_mb),
                "LARP_TRIM_AFTER_PREWARM=1: trimmed startup prewarm working set before live 3D"
            );
        }
        let keep_priv = trim_keep_private_enabled();
        let cap_mb = if keep_priv { trim_keep_private_max_mb() } else { 0 };
        let mut exclude: Vec<(usize, usize)> = Vec::new();
        if keep_priv && keep_xmem {
            for (base, len) in crate::regions::cpu_ranges() {
                exclude.push((base, base.saturating_add(len)));
            }
            if let Some((base, len)) = crate::pager::arena_range() {
                exclude.push((base, base.saturating_add(len)));
            }
            exclude.sort_unstable();
            let mut merged: Vec<(usize, usize)> = Vec::with_capacity(exclude.len());
            for (a, b) in exclude {
                if a >= b {
                    continue;
                }
                match merged.last_mut() {
                    Some(last) if a <= last.1 => last.1 = last.1.max(b),
                    _ => merged.push((a, b)),
                }
            }
            exclude = merged;
        }
        let t_priv = Instant::now();
        let keep_priv_ro = trim_keep_private_ro_opt_enabled();
        let st = scan_and_optionally_touch_private(&exclude, cap_mb << 20, keep_xmem, keep_priv_ro);
        let after_ws_mb = query_ws_mb(proc);
        tracing::info!(
            keep_xmem,
            keep_private = keep_priv,
            keep_private_ro = keep_priv_ro,
            cap_mb,
            private_rw_mb = st.private_rw_mb,
            private_ro_mb = st.private_ro_mb,
            private_wc_mb = st.private_wc_mb,
            private_noaccess_mb = st.private_noaccess_mb,
            mapped_mb = st.mapped_mb,
            image_mb = st.image_mb,
            xmem_mb,
            private_mb = st.touched_priv_mb,
            touched_image_mb = st.touched_img_mb,
            after_ws_mb,
            elapsed_ms = t_priv.elapsed().as_millis() as u64,
            "trim_after_prewarm: SEH page-touch summary"
        );
    });
}

pub fn wait_until_all_made() {
    if skip_startup_wait() {
        return;
    }
    let began = Instant::now();
    let waiting = WAITING.load(Ordering::Relaxed);
    feeder();
    AT_PHASES.store(true, Ordering::Relaxed);
    // Preserve the original startup hold if the title has already
    // reached this barrier. No trimming or world entry before it drains.
    while WAITING.load(Ordering::Acquire) > 0
        || (precompile() && holding_input())
    {
        std::thread::sleep(Duration::from_millis(50));
    }
    AT_PHASES.store(false, Ordering::Relaxed);
    tracing::info!(
        queued_at_its_start = waiting,
        ms = began.elapsed().as_millis() as u64,
        "pipelines: the title's render phases are built, it was held until every queued pipeline was made"
    );
    trim_working_set_once();
    crate::heaps::prewarm_upload_after_pipelines();
    crate::heaps::prewarm_host_staging_after_pipelines();
    crate::heaps::prewarm_zeroed_after_pipelines();
    static POST_PREWARM: std::sync::Once = std::sync::Once::new();
    POST_PREWARM.call_once(|| {
        prebind::run();
        crate::host::prewarm_mip_recorders();
        crate::texevents::prewarm_upload_arenas();
        crate::mips::prewarm_read_arenas();
        if let Some(hook) = ON_POST_PREWARM.get() {
            hook();
        }
        if precompile() {
            let (mut ready, mut failed, mut missing, mut deferred) = (0u64, 0u64, 0u64, 0u64);
            {
                let shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
                for p in shared.iter().flat_map(|m| m.values()) {
                    match p.made.get() {
                        Some(Some(_)) => ready += 1,
                        Some(None) => failed += 1,
                        None if p.warmed.load(Ordering::Relaxed) => deferred += 1,
                        None => missing += 1,
                    }
                }
            }
            tracing::info!(ready, failed, missing, limited = RETENTION_LIMITED.load(Ordering::Relaxed),
                deferred, loaded = super::blobs::LOADED.load(Ordering::Relaxed),
                compiled = super::blobs::MADE.load(Ordering::Relaxed),
                "resident pipeline inventory before gameplay");
            AFTER_BARRIER.store(true, Ordering::Release);
        }
    });
}

/// Pipelines made of those ever queued (by workers and by title threads).
static FINISHED: AtomicU64 = AtomicU64::new(0);

/// One left the queue made.
fn finished() {
    FINISHED.fetch_add(1, Ordering::Relaxed);
    if WAITING.fetch_sub(1, Ordering::Relaxed) == 1 {
        say_drained();
    }
}

/// Starts the thread that shows the queue's progress across the top of
/// the picture while pipelines are being made, a bar and "made / of" for
/// the batch since the queue was last empty (while the title is held, and
/// later for a batch of [`SHOWN_FROM`] or more), and that ends the hold.
fn progress() {
    /// A batch smaller than this after the hold is not shown: a handful
    /// made in play would flash the bar.
    const SHOWN_FROM: u64 = 10;
    let spawned = std::thread::Builder::new().name("larp-pipelines-progress".into()).spawn(|| {
        // What was finished when the batch began, and since when the queue is empty.
        let mut batch_from = FINISHED.load(Ordering::Relaxed);
        let mut batch_made_from = super::blobs::MADE.load(Ordering::Relaxed);
        let mut batch_loaded_from = super::blobs::LOADED.load(Ordering::Relaxed);
        let mut empty_since: Option<Instant> = None;
        let mut shown: Option<(u64, u64, bool)> = None;
        let mut last_commit_sample = Instant::now();
        let mut commit_warning_active = false;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            if (precompile() || keep_graphics_pipelines() || keep_drawn_pipelines_enabled())
                && last_commit_sample.elapsed() >= COMMIT_SAMPLE_INTERVAL
            {
                last_commit_sample = Instant::now();
                if let Some(commit) = SystemCommit::sample() {
                    if precompile() || keep_graphics_pipelines() {
                        let low = commit.headroom() < LOW_COMMIT_HEADROOM_BYTES;
                        if low && !commit_warning_active {
                            commit.report(LOW_COMMIT_HEADROOM_BYTES, "running");
                        }
                        commit_warning_active = low;
                    }
                    if keep_drawn_pipelines_enabled() && drawn_commit_headroom_low(commit.headroom()) {
                        refresh_drawn_commit_guard();
                    }
                }
            }
            let waiting = WAITING.load(Ordering::Relaxed);
            let made = FINISHED.load(Ordering::Relaxed).saturating_sub(batch_from);
            let of = made + waiting;
            let compiled = super::blobs::MADE.load(Ordering::Relaxed).saturating_sub(batch_made_from);
            let loaded = super::blobs::LOADED.load(Ordering::Relaxed).saturating_sub(batch_loaded_from);
            let loading_cache = loaded > 0 && loaded >= compiled;
            let hold = HOLD.load(Ordering::Relaxed);
            sample_startup_worker_limit(hold || AT_PHASES.load(Ordering::Relaxed));
            if waiting == 0 {
                let since = *empty_since.get_or_insert_with(Instant::now);
                if hold && LISTED_QUEUED.load(Ordering::Relaxed) && since.elapsed() >= HOLD_EMPTY {
                    HOLD.store(false, Ordering::Relaxed);
                    tracing::info!(
                        made,
                        resident_graphics = KEPT_FOR_DRAWS.load(Ordering::Relaxed),
                        loaded_with_blob = super::blobs::LOADED.load(Ordering::Relaxed),
                        skipped_with_blob = super::blobs::PASSED_OVER.load(Ordering::Relaxed),
                        manifest_skipped = super::manifest::SKIPPED.load(Ordering::Relaxed),
                        created_without_blob = super::blobs::MADE.load(Ordering::Relaxed),
                        "pipelines: every queued one is made, the title gets its input"
                    );
                    if preload_asked(std::env::var("LARP_PRELOAD").ok().as_deref()) {
                        preload_done(made);
                    }
                }
                if !HOLD.load(Ordering::Relaxed) {
                    batch_from = FINISHED.load(Ordering::Relaxed);
                    batch_made_from = super::blobs::MADE.load(Ordering::Relaxed);
                    batch_loaded_from = super::blobs::LOADED.load(Ordering::Relaxed);
                    if shown.take().is_some() {
                        crate::overlay::hide_top();
                    }
                    continue;
                }
            } else {
                empty_since = None;
            }
            if (hold || of >= SHOWN_FROM) && shown != Some((made, of, loading_cache)) {
                shown = Some((made, of, loading_cache));
                crate::overlay::show_at_top(progress_panel(made, of, loading_cache));
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "pipelines: no thread for their progress, the title is not held at its menu");
        HOLD.store(false, Ordering::Relaxed);
    }
}

/// The progress panel: the count, and a bar under it, the panel widened
/// for a title longer than the English one ([`crate::overlay::Panel::fit`]).
fn progress_panel(made: u64, of: u64, loading_cache: bool) -> crate::overlay::Panel {
    use crate::overlay::{Band, Panel, Row, Span, Tone};
    const COLUMNS: u16 = 40;
    let key = if loading_cache { "overlay.loading_pipelines" } else { "overlay.compiling_pipelines" };
    let title = larp_core::i18n::text(key);
    let count = format!("{made} / {of}");
    let count_w = larp_core::i18n::display_width(&count) as u16;
    let filled = if of == 0 { u16::MAX } else { (made * u64::from(u16::MAX) / of) as u16 };
    Panel {
        columns: COLUMNS,
        rows: vec![
            Row {
                band: Band::Plain,
                spans: vec![
                    Span { column: 0, text: title.into(), tone: Tone::Text },
                    Span { column: COLUMNS.saturating_sub(count_w), text: count, tone: Tone::Value },
                ],
            },
            Row { band: Band::Meter { parts: vec![(filled, [120, 170, 255])], mark: None, thick: 4 }, spans: Vec::new() },
        ],
    }
    .fit(COLUMNS)
}

/// Title pipelines created (with shaders): graphics and mesh, compute.
static CREATED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Pipeline wait reserved or spent by the newest frame seen.
type FrameSpent = (Option<u64>, Duration);

/// Waits for `p` while frame `frame` has budget left ([`WAIT_BUDGET`]).
///
/// The frame's budget is one for all threads together: a thread that
/// waits takes what is left of it and gives back what it did not use.
/// Counted only when a wait had ended, the budget was one per thread: each
/// of the title's five recording threads began its first wait of a frame
/// with nothing counted yet and waited the whole half second, 2.5 s of
/// waiting in every frame in which pipelines were being made (several runs:
/// "2504 ms waiting for pipelines" in each such frame).
fn run_with_frame_budget(
    spent_lock: &Mutex<FrameSpent>,
    budget: Duration,
    frame: u64,
    f: impl FnOnce(Duration),
) {
    let left = {
        let mut spent = spent_lock.lock().unwrap_or_else(|e| e.into_inner());
        match spent.0 {
            // A thread finishing an older frame cannot reopen its budget.
            Some(newest) if frame < newest => return,
            Some(newest) if frame == newest => {
                let left = budget.saturating_sub(spent.1);
                spent.1 += left;
                left
            }
            _ => {
                *spent = (Some(frame), budget);
                budget
            }
        }
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    f(left);
    let waited = started.elapsed().min(left);
    {
        let mut spent = spent_lock.lock().unwrap_or_else(|e| e.into_inner());
        // A frame that began meanwhile has its own budget.
        if spent.0 == Some(frame) {
            spent.1 = spent.1.saturating_sub(left - waited);
        }
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(
        crate::copystat::C::PipelineWaitUs,
        started.elapsed().as_micros() as u64,
    );
}

fn wait(p: &Pending, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait in the frame's budget");
    let _spike_pso = crate::host::spike_diag_timer_pso_sync();
    // The frame the budget belongs to, and what was waited of it (or is
    // taken by a thread waiting now).
    static SPENT: Mutex<FrameSpent> = Mutex::new((None, Duration::ZERO));
    run_with_frame_budget(&SPENT, WAIT_BUDGET, frame, |left| {
        // (A graphics pipeline takes a driver well under the budget mostly;
        // one made here can take longer, and the frame's budget is spent then.)
        let started = Instant::now();
        let here = !p.computes() && claim(p);
        if here {
            make_here(p);
        } else {
            until_made(p, left);
        }
        log_pipeline_stall(p, started.elapsed(), here, frame);
    });
}

/// Waits up to `budget` per title frame (shared across all threads) for a
/// worker to finish `p`, never calling `make_here()` on the title thread.
fn wait_budgeted(p: &Pending, frame: u64, budget: Duration) {
    let _zone = larp_tracy::zone!("pipeline: budgeted worker wait");
    let _spike_pso = crate::host::spike_diag_timer_pso_sync();
    static SPENT: Mutex<FrameSpent> = Mutex::new((None, Duration::ZERO));
    run_with_frame_budget(&SPENT, budget, frame, |left| {
        until_made(p, left);
    });
}

/// Where a pipeline stands with the makers.
const NOT_QUEUED: u8 = 0;
/// Listed, or created by the title, and asked for by nothing yet.
const QUEUED: u8 = 1;
/// Tier-0 compute pipeline pinned in `hot-compute-psos.txt`: ahead of normal
/// compute and graphics prewarm, behind live `REQUESTED` asks.
const HOT_COMPUTE_QUEUED: u8 = 2;
/// A draw or dispatch asks for it now ([`ready`]): ahead of the queued.
const REQUESTED: u8 = 3;
const MAKING: u8 = 4;

struct Queue {
    /// Tier-0 hot compute pipelines (`hot-compute-psos.txt`), made first after
    /// live `REQUESTED` asks.
    hot_compute_queued: VecDeque<Arc<Pending>>,
    /// Compute pipelines, made ahead of the graphics variants: the slowest
    /// to make start with every worker free, not as the last few. (Each
    /// lane in the order queued: largest shaders first took a quarter
    /// longer, 2,164 s against 1,731 s for the whole set made anew.)
    compute_queued: VecDeque<Arc<Pending>>,
    queued: VecDeque<Arc<Pending>>,
    requested: VecDeque<Arc<Pending>>,
    started_shaders: BTreeSet<usize>,
    first_compiles: Vec<(usize, usize)>,
}

impl Queue {
    const fn new() -> Self {
        Self {
            hot_compute_queued: VecDeque::new(),
            compute_queued: VecDeque::new(),
            queued: VecDeque::new(),
            requested: VecDeque::new(),
            started_shaders: BTreeSet::new(),
            first_compiles: Vec::new(),
        }
    }

    /// Queues a pipeline, or puts a queued one among those asked for.
    /// Returns whether it is new to the queue, or `None` if nothing changed.
    fn push(&mut self, p: &Arc<Pending>, priority: u8) -> Option<bool> {
        let prev = p.queue_state.load(Ordering::Relaxed);
        if prev >= priority {
            return None;
        }
        p.queue_state.store(priority, Ordering::Relaxed);
        if priority == REQUESTED {
            self.requested.push_back(p.clone());
        } else if priority == HOT_COMPUTE_QUEUED {
            self.hot_compute_queued.push_back(p.clone());
        } else if p.computes() {
            self.compute_queued.push_back(p.clone());
        } else {
            self.queued.push_back(p.clone());
        }
        Some(prev == NOT_QUEUED)
    }

    #[cfg(test)]
    fn pop(&mut self, worker: usize) -> Option<Arc<Pending>> {
        self.pop_with_background(worker, true)
    }

    fn pop_with_background(&mut self, worker: usize, background: bool) -> Option<Arc<Pending>> {
        // A requested entry can have been claimed by a title thread ([`claim`]).
        let requested = std::iter::from_fn(|| self.requested.pop_front())
            .find(|p| p.queue_state.load(Ordering::Relaxed) == REQUESTED);
        if requested.is_none() && !background {
            return None;
        }
        // A queued entry can have been asked for since, and claimed.
        let p = requested
            .or_else(|| {
                std::iter::from_fn(|| self.hot_compute_queued.pop_front())
                    .find(|p| p.queue_state.load(Ordering::Relaxed) == HOT_COMPUTE_QUEUED)
            })
            .or_else(|| {
                std::iter::from_fn(|| self.compute_queued.pop_front())
                    .find(|p| p.queue_state.load(Ordering::Relaxed) == QUEUED)
            })
            .or_else(|| self.pop_graphics())?;
        if stagger_shader_compiles() {
            for key in p.stage_keys() {
                if self.started_shaders.insert(key) {
                    self.first_compiles.push((worker, key));
                }
            }
        }
        p.queue_state.store(MAKING, Ordering::Relaxed);
        Some(p)
    }

    fn pop_graphics(&mut self) -> Option<Arc<Pending>> {
        while self.queued.front().is_some_and(|p| p.queue_state.load(Ordering::Relaxed) != QUEUED) {
            self.queued.pop_front();
        }
        if self.first_compiles.is_empty() {
            return self.queued.pop_front();
        }
        // Keep the first-use order of priority lanes. For speculative
        // graphics work, look ahead for a pipeline whose first compile
        // will not duplicate one the driver already has in flight.
        let ahead = self.queued.iter().take(256).position(|p| {
            p.queue_state.load(Ordering::Relaxed) == QUEUED
                && !p.stage_keys().any(|key| self.first_compiles.iter().any(|&(_, active)| active == key))
        });
        self.queued.remove(ahead.unwrap_or(0))
    }
}
static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());
static AVAILABLE: Condvar = Condvar::new();

fn stagger_shader_compiles() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_STAGGER_SHADER_COMPILES").is_some_and(|value| value == "1"))
}

/// Queues `p`, or puts it ahead of the queued for a draw that asks. Queue
/// changes and worker claims happen under the same lock.
fn start(p: &Arc<Pending>, priority: u8) {
    // An ask looks under the lock ([`Queue::push`]): a worker may be about
    // to release the pipeline it is making ([`Pending::make`]).
    if priority != REQUESTED && p.queue_state.load(Ordering::Relaxed) >= priority {
        return;
    }
    if !workers() {
        if p.queue_state.swap(MAKING, Ordering::Relaxed) == NOT_QUEUED {
            p.make();
        }
        return;
    }
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(new) = queue.push(p, priority) {
        if new {
            PEAK.fetch_max(WAITING.fetch_add(1, Ordering::Relaxed) + 1, Ordering::Relaxed);
        }
        if STARTUP_WORKER_LIMIT.load(Ordering::Relaxed) == usize::MAX {
            AVAILABLE.notify_one();
        } else {
            AVAILABLE.notify_all();
        }
    }
}

fn next(worker: usize) -> Arc<Pending> {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let limit = STARTUP_WORKER_LIMIT.load(Ordering::Relaxed);
        if let Some(p) = queue.pop_with_background(worker, worker < limit) {
            return p;
        }
        queue = AVAILABLE.wait(queue).unwrap_or_else(|e| e.into_inner());
    }
}

/// How many workers make pipelines: three quarters of the logical
/// processors, 2 to 24. A worker is busy for the whole of a compile (the
/// driver's compiler runs on the calling thread), and the whole set is
/// made while the title stands at its menu ([`holding_input`]), where it
/// has little to do itself. On a 32-thread PC (16 cores) the
/// driver's compiles run side by side, at a cost each: the 176 compute
/// pipelines over 0.2 s that one run made one or two at a time took 344 s
/// there, 427 s with eight in flight (1.24 times as long each)
/// and 710 s with 24 (an offline warm of that time on an empty cache, our
/// translation on the same threads, 2.06 times): 8 / 1.24 = 6.5 and
/// 24 / 2.06 = 11.7 compiles' worth at once. Offline, 32 threads made the
/// 83,579 listed pipelines anew in 253 s.
///
/// Fewer on a PC with less memory ([`default_workers_for`]), and more
/// while the title is held at its menu ([`hold_workers_for`]): the second
/// count, of which those past the first leave when the hold ends.
/// `LARP_PRELOAD_THREADS` (or `LARP_PRELOAD_CPU`) sets one count for both:
/// `low`, `medium`, `high`, `max` or a number.
fn worker_count() -> (usize, usize) {
    let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
    let ram_gib = total_ram_gib();
    let default = default_workers_for(logical, ram_gib);
    let env_val = std::env::var("LARP_PRELOAD_THREADS")
        .or_else(|_| std::env::var("LARP_PRELOAD_CPU"))
        .ok();
    let asked = match env_val.as_deref().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("low") => Some((logical / 4).max(1)),
        Some("medium" | "med") => Some((logical / 2).max(2)),
        Some("high") => Some((logical * 3 / 4).clamp(2, 24)),
        Some("max" | "full") => Some(logical.clamp(2, 32)),
        Some(n) => n.parse::<usize>().ok().map(|v| v.clamp(1, 32)),
        None => None,
    };
    let (workers, while_held) = match asked {
        Some(n) => (n, n),
        None => {
            // Cap automatic boot/hold concurrency at 8 workers so concurrent
            // D3D12 cached-PSO loads do not spike RAM (~49 GB) and starve
            // `CreateHeap` headroom during initial load.
            let while_held = hold_workers_for(logical, ram_gib).min(8);
            (default.min(while_held), while_held)
        }
    };
    tracing::info!(workers, while_held, logical, ram_gib = ?ram_gib, "host pipeline workers: started");
    (workers, while_held)
}

/// Installed physical RAM in GiB (rounded down), or `None` if unavailable.
fn total_ram_gib() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: `dwLength` is initialized to the struct's exact size.
    if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 && mem.ullTotalPhys > 0 {
        Some(mem.ullTotalPhys >> 30)
    } else {
        None
    }
}

/// Default pipeline compiler worker count: scaled to CPU threads AND capped by
/// physical RAM so concurrent D3D12 driver compiles (~400–600 MB working set each)
/// do not exhaust system memory or thrash the pagefile on 16–32 GiB PCs.
///
/// Measured on 12 threads with 32 GiB, the whole set made anew (83,961
/// pipelines, the driver's own cache empty): 8 workers 2,104 s and 9.9 GB
/// private at most, 9 workers 1,854 s and 9.5 GB, 12 workers 1,723 s and
/// 11.5 GB with 13 GB of the PC's memory still free.
fn default_workers_for(logical: usize, ram_gib: Option<u64>) -> usize {
    let cpu_target = (logical * 3 / 4).clamp(2, 24);
    cpu_target.min(memory_cap(ram_gib)).max(2)
}

/// The most workers a PC's memory lets compile at once.
fn memory_cap(ram_gib: Option<u64>) -> usize {
    // (A PC sold with n GiB reports a little under it: 31 for 32.)
    match ram_gib {
        Some(gb) if gb <= 16 => 4,
        Some(gb) if gb <= 24 => 6,
        Some(gb) if gb <= 32 => 12,
        Some(gb) if gb <= 64 => 16,
        Some(_) => 24,
        None => 8,
    }
}

/// How many workers make pipelines while the title is held at its menu
/// ([`holding_input`]): one for each logical processor, up to 24 and to what
/// the memory lets ([`memory_cap`]). The title draws its menu and nothing
/// else then, and the workers stay below its threads' priority.
fn hold_workers_for(logical: usize, ram_gib: Option<u64>) -> usize {
    logical.clamp(2, 24).min(memory_cap(ram_gib)).max(default_workers_for(logical, ram_gib))
}

/// Whether worker `index` leaves: one of those only the hold has
/// ([`hold_workers_for`]), once the hold is over.
fn leaves(index: usize, steady: usize, holding: bool) -> bool {
    index >= steady && !holding
}

/// The pipeline workers' stack size, if not the default (2 MiB).
///
/// The host driver compiles on these threads: under Wine, vkd3d-proton's
/// DXIL to SPIR-V translation recurses deep enough to pass 2 MiB on some of
/// the title's programs (taken from the Darner fork, `0a7cc751e`).
/// `LARP_WORKER_STACK_MB=<n>` sets it (`0`: the default); unset, 64 MiB
/// under Wine, the default elsewhere. Reserved, not committed: it costs
/// address space, not memory.
fn worker_stack() -> Option<usize> {
    let mb = std::env::var("LARP_WORKER_STACK_MB").ok().and_then(|v| v.trim().parse::<usize>().ok());
    match mb {
        Some(0) => None,
        Some(mb) => Some(mb.min(1024) << 20),
        None => crate::host::on_wine().then_some(64 << 20),
    }
}

/// Starts the workers ([`worker_count`]) on first use.
fn workers() -> bool {
    static RUNNING: OnceLock<bool> = OnceLock::new();
    *RUNNING.get_or_init(|| {
        let mut running = false;
        let (steady, while_held) = worker_count();
        for i in 0..while_held {
            let mut builder = std::thread::Builder::new().name(format!("larp-pipelines-{i}"));
            if let Some(stack) = worker_stack() {
                builder = builder.stack_size(stack);
            }
            let spawned = builder.spawn(move || {
                    let mut raised: Option<bool> = None;
                    let priority = if wait_boost_enabled() { WORKER_PRIORITY.get(i) } else { None };
                    if let Some(priority) = priority {
                        priority.register();
                    }
                    loop {
                        if leaves(i, steady, holding_input()) {
                            WORKERS.fetch_sub(1, Ordering::Relaxed);
                            return;
                        }
                        let asked = Instant::now();
                        let p = next(i);
                        // Below the title's own threads (loading, recording),
                        // but not while it is held at its menu, where it has
                        // little to do ([`raise_in_hold`]).
                        let raise = raised_now(holding_input(), raise_in_hold());
                        let boost = priority.and_then(|worker| worker.begin(&p, i, raise));
                        if boost.is_none() && raised != Some(raise) {
                            raised = Some(raise);
                            // SAFETY: a plain call on our own thread.
                            unsafe {
                                use windows::Win32::System::Threading::*;
                                let priority =
                                    if raise { THREAD_PRIORITY_NORMAL } else { THREAD_PRIORITY_BELOW_NORMAL };
                            let _ = SetThreadPriority(GetCurrentThread(), priority);
                            }
                        }
                        let began = Instant::now();
                        BUSY.fetch_add(1, Ordering::Relaxed);
                        p.make();
                        drop(boost);
                        if stagger_shader_compiles() {
                            QUEUE.lock().unwrap_or_else(|e| e.into_inner()).first_compiles.retain(|&(worker, _)| worker != i);
                        }
                        BUSY.fetch_sub(1, Ordering::Relaxed);
                        let ns = |d: Duration| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX);
                        WORKER_NS[0].fetch_add(ns(began - asked), Ordering::Relaxed);
                        WORKER_NS[1].fetch_add(ns(began.elapsed()), Ordering::Relaxed);
                        finished();
                    }
                });
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "host pipeline workers: one not started");
            } else {
                WORKERS.fetch_add(1, Ordering::Relaxed);
                running = true;
            }
        }
        running
    })
}

/// Whether the workers run at normal priority while the title is held at
/// its menu ([`holding_input`]), and below normal only from then on.
/// `LARP_PIPELINE_HOLD_PRIORITY=normal|below`.
fn raise_in_hold() -> bool {
    static RAISE: OnceLock<bool> = OnceLock::new();
    *RAISE.get_or_init(|| parse_raise_in_hold(std::env::var("LARP_PIPELINE_HOLD_PRIORITY").ok().as_deref()))
}

fn parse_raise_in_hold(value: Option<&str>) -> bool {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("normal" | "1") => true,
        Some("below" | "below_normal" | "0") => false,
        _ => RAISE_IN_HOLD_DEFAULT,
    }
}

const RAISE_IN_HOLD_DEFAULT: bool = false;

/// Whether a worker runs at normal priority for the pipeline it makes next.
fn raised_now(holding: bool, raise_in_hold: bool) -> bool {
    holding && raise_in_hold
}

fn wait_boost_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_PIPELINE_WAIT_BOOST").is_some_and(|value| value == "1"))
}

// One priority owner per worker. Its lock covers both the current job's
// identity and priority changes so a late waiter cannot boost the next job.
struct WorkerPriority {
    state: Mutex<WorkerPriorityState>,
}

struct WorkerPriorityState {
    handle: usize,
    normal: Option<bool>,
}

static WORKER_PRIORITY: [WorkerPriority; 64] = [const {
    WorkerPriority { state: Mutex::new(WorkerPriorityState { handle: 0, normal: None }) }
}; 64];

impl WorkerPriority {
    fn register(&self) {
        use windows_sys::Win32::Foundation::DuplicateHandle;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, THREAD_SET_LIMITED_INFORMATION};
        let mut handle = std::ptr::null_mut();
        // SAFETY: duplicate the current worker's pseudo-handle for use by waiters.
        let ok = unsafe {
            DuplicateHandle(GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(),
                &mut handle, THREAD_SET_LIMITED_INFORMATION, 0, 0)
        } != 0;
        if ok {
            self.state.lock().unwrap_or_else(|e| e.into_inner()).handle = handle as usize;
        }
    }

    fn begin<'a>(&'a self, p: &'a Pending, index: usize, normal: bool) -> Option<WorkerBoost<'a>> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.handle == 0 {
            return None;
        }
        // Pair with the first request and the waiter's ownership check.
        // At least one sees the other when the first request races this claim.
        let maker = index + 1;
        p.maker.store(maker, Ordering::SeqCst);
        let requested = p.asked.load(Ordering::SeqCst) != u64::MAX;
        state.set(normal || requested);
        Some(WorkerBoost { worker: self, pipeline: p, maker })
    }
}

impl WorkerPriorityState {
    fn set(&mut self, normal: bool) {
        use windows_sys::Win32::System::Threading::{SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL};
        if self.normal == Some(normal) {
            return;
        }
        let priority = if normal { THREAD_PRIORITY_NORMAL } else { THREAD_PRIORITY_BELOW_NORMAL };
        // SAFETY: the handle belongs to this compiler worker. The worker's
        // mutex serializes all uses, and the bounded handle lives for the run.
        if unsafe { SetThreadPriority(self.handle as _, priority) } != 0 {
            self.normal = Some(normal);
        }
    }
}

struct WorkerBoost<'a> {
    worker: &'a WorkerPriority,
    pipeline: &'a Pending,
    maker: usize,
}

impl Drop for WorkerBoost<'_> {
    fn drop(&mut self) {
        let _guard = self.worker.state.lock().unwrap_or_else(|e| e.into_inner());
        // A blob-only release can be reclaimed before this worker leaves
        // make(). Keep ownership already published by the successor.
        let _ = self.pipeline.maker.compare_exchange(self.maker, 0, Ordering::Release, Ordering::Relaxed);
    }
}

fn boost_maker(p: &Pending) {
    if !wait_boost_enabled() {
        return;
    }
    let maker = p.maker.load(Ordering::SeqCst);
    let Some(worker) = maker.checked_sub(1).and_then(|index| WORKER_PRIORITY.get(index)) else { return };
    let mut state = worker.state.lock().unwrap_or_else(|e| e.into_inner());
    if p.maker.load(Ordering::Acquire) == maker && p.made.get().is_none() {
        let _zone = larp_tracy::zone!("pipeline: raise the worker a draw is waiting for");
        state.set(true);
    }
}

/// The workers' time since the start, in ns: waiting for a pipeline to
/// make, and making them (of which the translations' and the host's are
/// `TRANSLATION_NS` and the blobs' counts). Read by [`say_drained`].
static WORKER_NS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The most pipelines waiting at once since the workers last ran out.
static PEAK: AtomicU64 = AtomicU64::new(0);

/// The workers ran out of work: the "host pipelines: all made" line, after
/// a batch of 10 or more.
fn say_drained() {
    use super::blobs::{LOADED, MADE};
    if PEAK.swap(0, Ordering::Relaxed) >= 10 {
        tracing::debug!(
            made = MADE.load(Ordering::Relaxed),
            loaded = LOADED.load(Ordering::Relaxed),
            made_by_title_threads = MADE_HERE.load(Ordering::Relaxed),
            kept_for_draws = KEPT_FOR_DRAWS.load(Ordering::Relaxed),
            kept_compute = KEPT_COMPUTE.load(Ordering::Relaxed),
            released_unasked = RELEASED.load(Ordering::Relaxed),
            not_made_blob_on_disk = super::blobs::PASSED_OVER.load(Ordering::Relaxed),
            lasting_waits_kept = KEPT[0].load(Ordering::Relaxed),
            lasting_waits_lost = KEPT[1].load(Ordering::Relaxed),
            lasting_wait_ms = KEPT_MS.load(Ordering::Relaxed),
            created_graphics = CREATED[0].load(Ordering::Relaxed),
            created_compute = CREATED[1].load(Ordering::Relaxed),
            short_wait_episodes = SHORT[0].load(Ordering::Relaxed),
            short_wait_episode_ms = SHORT[1].load(Ordering::Relaxed),
            watchdog_feeds = FEEDS.load(Ordering::Relaxed),
            resident_gb = format_args!("{:.1}", crate::host::private_resident() as f64 / 1e9),
            workers_waiting_s = WORKER_NS[0].load(Ordering::Relaxed) / 1_000_000_000,
            workers_making_s = WORKER_NS[1].load(Ordering::Relaxed) / 1_000_000_000,
            translating_s = super::TRANSLATION_NS[0].load(Ordering::Relaxed) / 1_000_000_000,
            waiting_for_translations_s =
                super::TRANSLATION_NS[1].load(Ordering::Relaxed) / 1_000_000_000,
            "host pipelines: all made"
        );
    }
}

/// Breakable-glass alpha prepass pixel shader that crashes AMD's `amdxc64`
/// shader compiler on RX 9060 XT / 9070 XT (RDNA 3/4). Skipped automatically
/// on AMD GPUs unless `LARP_AMD_GLASS_PREPASS=1`.
const AMD_GLASS_PREPASS: &str = "cad3ecfdcdcf2a7d";

/// Shader hashes whose pipelines are skipped via `LARP_LEAVE_OUT=<hash>[,...]`.
fn leave_out() -> &'static [String] {
    static HASHES: OnceLock<Vec<String>> = OnceLock::new();
    HASHES.get_or_init(|| {
        std::env::var("LARP_LEAVE_OUT")
            .unwrap_or_default()
            .split(',')
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .collect()
    })
}

fn amd_glass_left_out(shaders: &[Arc<Shader>]) -> bool {
    static KEEP: OnceLock<bool> = OnceLock::new();
    if *KEEP.get_or_init(|| std::env::var_os("LARP_AMD_GLASS_PREPASS").is_some_and(|v| v == "1")) {
        return false;
    }
    static IS_AMD: OnceLock<bool> = OnceLock::new();
    let is_amd = *IS_AMD.get_or_init(|| crate::host::host().is_some_and(|h| h.is_amd()));
    is_amd && shaders.iter().any(|s| s.hash.eq_ignore_ascii_case(AMD_GLASS_PREPASS))
}

fn left_out(shaders: &[Arc<Shader>]) -> Option<&'static str> {
    if !leave_out().is_empty() && shaders.iter().any(|s| leave_out().contains(&s.hash)) {
        return Some("named in LARP_LEAVE_OUT");
    }
    if amd_glass_left_out(shaders) {
        return Some("AMD amdxc64 breakable-glass prepass crash workaround (LARP_AMD_GLASS_PREPASS=1 keeps it)");
    }
    None
}

/// `LARP_PRELOAD=1` (off unless set): the run only makes the pipelines the
/// list of earlier runs names, then leaves before any input, once the
/// list and the blobs are on disk; the next start finds them all and its
/// hold at the menu is short. `LARP_PRELOAD_FLUSH_S` (default 120): how long
/// it waits at most for the blob writer before leaving.
fn preload_done(made: u64) {
    super::blobs::save_created();
    // The blobs are written by their own thread: until it has none left.
    let limit = Duration::from_secs(flush_limit_s(std::env::var("LARP_PRELOAD_FLUSH_S").ok().as_deref()));
    let began = Instant::now();
    while !flushed(super::blobs::queued_writes(), began.elapsed(), limit) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let not_written = super::blobs::queued_writes();
    tracing::info!(made, blobs_not_written = not_written, "pipelines: preload done, leaving");
    std::process::exit(0);
}

const PRELOAD_FLUSH_S: u64 = 120;

/// Whether `LARP_PRELOAD`'s value asks for a preload run, which leaves
/// before any input: only `1` (or `on`, `true`, `yes`), case and
/// surrounding whitespace ignored. Anything else, empty and `0 ` (cmd
/// keeps the space in `set LARP_PRELOAD=0 && ...`) among them, is a
/// normal run.
fn preload_asked(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// `LARP_PRELOAD_FLUSH_S`'s value in seconds, [`PRELOAD_FLUSH_S`] when unset or not a number.
fn flush_limit_s(value: Option<&str>) -> u64 {
    value.and_then(|s| s.trim().parse().ok()).unwrap_or(PRELOAD_FLUSH_S)
}

/// Whether a preload run leaves: the blob writer has none queued (and had
/// a moment to be handed the last), or `limit` has passed. With a fixed
/// wait of 10 s a run of 12 workers left 5,722 of 74,632 blobs unwritten.
fn flushed(queued: u64, waited: Duration, limit: Duration) -> bool {
    waited >= limit || (queued == 0 && waited >= Duration::from_secs(1).min(limit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_quad_names_require_both_programs_and_correct_stages() {
        let vs = b"v:VS_TransformSkin_VfxVBuffer_deadBEEF_Wrapped";
        let ps = b"PS_VfxVBuffer_abcdef01_Wrapped";
        let ms = b"g:MS_VS_PropFoliageDeferredFire_1234abcd_Wrapped";
        let fire = b"PS_PropFoliageDeferred_AlphaClip_FireNC_87654321_Wrapped";
        assert!(debris_quad("mesh", "6b21ace6e559fae0", "c25e7a8a60f37d2c"));
        assert!(!debris_quad("mesh", "6b21ace6e559fae0", "other"));
        assert!(effect_quad_programs("vertex", vs, ps));
        let clip = b"PS_VfxVBuffer_AlphaClip_0e67afa3_Wrapped";
        assert!(effect_quad_programs("vertex", b"VS_Transform_VfxVBuffer_AlphaClip_0e67afa3_Wrapped", clip));
        assert!(effect_quad_programs("vertex", b"VS_TransformSkin_VfxVBuffer_AlphaClip_Wrapped", clip));
        assert!(!effect_quad_programs("vertex", vs, clip));
        assert!(effect_quad_programs("mesh", ms, fire));
        assert!(effect_quad_programs("mesh", b"MSNC_VS_PropFoliageSkinDeferredFire_Wrapped", fire));
        let ped = b"PS_DeferredPedTexturedNC_Packed_Wrapped";
        assert!(effect_quad_programs("mesh", b"MSNC_VS_PedTransformSkinD_Packed_Wrapped", ped));
        assert!(!effect_quad_programs("mesh", b"MSNC_VS_PedTransformSkinD_Wrapped", ped));
        assert!(!effect_quad_programs("mesh", vs, ps));
        assert!(!effect_quad_programs("vertex", vs, fire));
        assert!(effect_quad_programs("vertex", b"VS_Transform_VfxVBuffer_Wrapped", ps));
        assert!(!effect_quad_programs("vertex", vs, b"PS_VfxVBuffer_Other_Wrapped"));
        assert!(!effect_quad_programs("vertex", vs, b"PS_VfxVBuffer_1234abcd"));
        assert!(!effect_quad_programs("mesh", &[], fire));
    }

    #[test]
    fn commit_headroom_saturates_at_zero() {
        let commit = SystemCommit { used: 60 << 30, limit: 64 << 30 };
        assert_eq!(commit.headroom(), 4 << 30);
        let over_limit = SystemCommit { used: 65 << 30, ..commit };
        assert_eq!(over_limit.headroom(), 0);
    }

    #[test]
    fn only_disk_warmed_unasked_pipelines_become_eligible_for_recreation() {
        let base = Arc::new(Pending::new(Vec::new(), None));
        let quad = Pending::quad_of(&base);
        for pipeline in [&*base, &quad] {
            pipeline.queue_state.store(MAKING, Ordering::Relaxed);
            assert!(!pipeline.release_if_unasked(true));
            assert!(!pipeline.warmed.load(Ordering::Relaxed));
            assert_eq!(pipeline.queue_state.load(Ordering::Relaxed), MAKING);

            pipeline.asked.store(0, Ordering::Relaxed);
            assert!(!pipeline.release_if_unasked(false));
            assert_eq!(pipeline.queue_state.load(Ordering::Relaxed), MAKING);

            pipeline.asked.store(u64::MAX, Ordering::Relaxed);
            assert!(pipeline.release_if_unasked(false));
            assert!(pipeline.warmed.load(Ordering::Relaxed));
            assert_eq!(pipeline.queue_state.load(Ordering::Relaxed), NOT_QUEUED);
        }
    }

    #[test]
    fn preload_runs_only_when_asked_for() {
        assert!(!preload_asked(None));
        // `set LARP_PRELOAD=0 && larp ...` in cmd keeps the space before `&&`.
        for off in ["0", "0 ", " 0", "", " ", "off", "OFF", "false", "no"] {
            assert!(!preload_asked(Some(off)), "{off:?}");
        }
        for on in ["1", " 1 ", "on", "True", "yes"] {
            assert!(preload_asked(Some(on)), "{on:?}");
        }
    }

    #[test]
    fn flush_limit_reads_a_padded_number() {
        assert_eq!(flush_limit_s(None), PRELOAD_FLUSH_S);
        assert_eq!(flush_limit_s(Some("30")), 30);
        assert_eq!(flush_limit_s(Some("30 ")), 30);
        assert_eq!(flush_limit_s(Some("soon")), PRELOAD_FLUSH_S);
    }

    #[test]
    fn parse_wait_budget_handles_opt_in_values() {
        assert_eq!(parse_wait_budget(None), None);
        assert_eq!(parse_wait_budget(Some("")), None);
        assert_eq!(parse_wait_budget(Some("0")), None);
        assert_eq!(parse_wait_budget(Some(" 0 ")), None);
        assert_eq!(parse_wait_budget(Some("-5")), None);
        assert_eq!(parse_wait_budget(Some("invalid")), None);
        assert_eq!(parse_wait_budget(Some("8")), Some(Duration::from_millis(8)));
        assert_eq!(parse_wait_budget(Some(" 12 ")), Some(Duration::from_millis(12)));
    }

    #[test]
    fn default_workers_are_capped_by_memory_and_never_exceed_the_processors_share() {
        // 12 threads: 9 by the processors, 8 with 32 GiB (reported as 31).
        assert_eq!(default_workers_for(12, Some(31)), 9);
        assert_eq!(default_workers_for(12, Some(32)), 9);
        assert_eq!(default_workers_for(24, Some(31)), 12);
        assert_eq!(default_workers_for(12, Some(15)), 4);
        assert_eq!(default_workers_for(12, Some(23)), 6);
        assert_eq!(default_workers_for(12, Some(63)), 9);
        assert_eq!(default_workers_for(12, None), 8);
        // A large PC keeps what it had without the cap.
        assert_eq!(default_workers_for(32, Some(63)), 16);
        assert_eq!(default_workers_for(32, Some(127)), 24);
        assert_eq!(default_workers_for(64, Some(255)), 24);
        // Never fewer than 2, and memory never raises the count.
        assert_eq!(default_workers_for(1, Some(7)), 2);
        assert_eq!(default_workers_for(4, Some(127)), 3);
    }

    fn pending(stage: &'static str, name: &str) -> Arc<Pending> {
        let shader = Arc::new(Shader {
            stage,
            hash: name.to_owned(),
            cull: false,
            container: Default::default(),
            translated: OnceLock::new(),
            quad: OnceLock::new(),
        });
        Arc::new(Pending::new(vec![shader], None))
    }

    fn drained(queue: &mut Queue) -> Vec<String> {
        std::iter::from_fn(|| queue.pop(0)).map(|p| p.shaders[0].hash.clone()).collect()
    }

    #[test]
    fn queue_makes_asked_first_then_compute_then_graphics() {
        let mut queue = Queue::new();
        let [v1, c1, v2, c2] =
            [pending("vertex", "v1"), pending("compute", "c1"), pending("vertex", "v2"), pending("compute", "c2")];
        for p in [&v1, &c1, &v2, &c2] {
            assert_eq!(queue.push(p, QUEUED), Some(true));
        }
        // Queued again changes nothing; asked for, it goes ahead of all.
        assert_eq!(queue.push(&v1, QUEUED), None);
        assert_eq!(queue.push(&v2, REQUESTED), Some(false));
        assert_eq!(drained(&mut queue), ["v2", "c1", "c2", "v1"]);
        assert_eq!(v1.queue_state.load(Ordering::Relaxed), MAKING);
    }

    #[test]
    fn queue_passes_over_one_a_title_thread_claimed() {
        let mut queue = Queue::new();
        let [a, b] = [pending("compute", "a"), pending("compute", "b")];
        queue.push(&a, QUEUED);
        queue.push(&b, QUEUED);
        a.queue_state.store(MAKING, Ordering::Relaxed);
        assert_eq!(drained(&mut queue), ["b"]);
    }

    #[test]
    fn hold_priority_switch_parses() {
        assert!(parse_raise_in_hold(Some("normal")));
        assert!(parse_raise_in_hold(Some(" 1 ")));
        assert_eq!(parse_raise_in_hold(Some("other")), RAISE_IN_HOLD_DEFAULT);
        assert!(!parse_raise_in_hold(Some("Below")));
        assert_eq!(parse_raise_in_hold(None), RAISE_IN_HOLD_DEFAULT);
    }

    #[test]
    fn the_hold_has_a_worker_for_each_processor_within_the_memory_and_the_extra_leave_after() {
        assert_eq!(hold_workers_for(12, Some(31)), 12);
        assert_eq!(hold_workers_for(12, Some(15)), 4);
        assert_eq!(hold_workers_for(12, Some(23)), 6);
        assert_eq!(hold_workers_for(16, Some(31)), 12);
        assert_eq!(hold_workers_for(32, Some(63)), 16);
        assert_eq!(hold_workers_for(64, Some(255)), 24);
        assert_eq!(hold_workers_for(1, None), 2);
        for (logical, ram) in [(1, None), (4, Some(7)), (12, Some(31)), (32, Some(127)), (128, Some(15))] {
            assert!(hold_workers_for(logical, ram) >= default_workers_for(logical, ram), "{logical} {ram:?}");
        }
        // Workers 0..9 stay; 9..12 leave once the hold is over, not before.
        assert!(!leaves(8, 9, false));
        assert!(!leaves(9, 9, true));
        assert!(leaves(9, 9, false));
        assert!(leaves(11, 9, false));
    }

    #[test]
    fn a_preload_run_leaves_when_the_writer_has_none_queued_or_at_its_limit() {
        let s = Duration::from_secs;
        assert!(!flushed(5, s(0), s(120)));
        assert!(!flushed(5, s(119), s(120)));
        assert!(flushed(5, s(120), s(120)));
        // Not in its first second: the last blobs may not be queued yet.
        assert!(!flushed(0, Duration::from_millis(500), s(120)));
        assert!(flushed(0, s(1), s(120)));
        assert!(flushed(0, s(0), s(0)));
    }

    #[test]
    fn a_wait_is_said_only_when_long_and_in_play() {
        assert!(long_in_play(LONG_WAIT, false));
        assert!(long_in_play(Duration::from_secs(5), false));
        assert!(!long_in_play(LONG_WAIT - Duration::from_millis(1), false));
        assert!(!long_in_play(Duration::from_secs(5), true));
    }

    #[test]
    fn workers_are_raised_only_while_the_title_is_held_and_only_if_asked() {
        assert!(raised_now(true, true));
        assert!(!raised_now(false, true));
        assert!(!raised_now(true, false));
        assert!(!raised_now(false, false));
    }

    #[test]
    fn drawn_pipeline_residency_defaults_on_with_opt_out_and_commit_guard() {
        assert!(parse_keep_drawn_pipelines(None));
        assert!(parse_keep_drawn_pipelines(Some("")));
        assert!(parse_keep_drawn_pipelines(Some("1")));
        assert!(parse_keep_drawn_pipelines(Some("on")));
        assert!(!parse_keep_drawn_pipelines(Some("0")));
        assert!(!parse_keep_drawn_pipelines(Some("off")));
        assert!(!parse_keep_drawn_pipelines(Some("FALSE")));
        assert!(!parse_keep_drawn_pipelines(Some(" no ")));

        assert!(drawn_commit_headroom_low(DRAWN_LOW_COMMIT_HEADROOM_BYTES - 1));
        assert!(!drawn_commit_headroom_low(DRAWN_LOW_COMMIT_HEADROOM_BYTES));
        assert!(!drawn_commit_headroom_low(16 << 30));
    }

    #[test]
    fn quad_mask_variants_skip_wait_budget_while_normal_pipelines_keep_dropped_once_guard() {
        let b = Some(Duration::from_millis(8));
        // With LARP_QUAD_VARIANT_WAIT=1, an unset budget keeps the default path.
        for lasting in [false, true] {
            for is_quad in [false, true] {
                for dropped_once in [false, true] {
                    assert_eq!(budgeted_wait(lasting, is_quad, dropped_once, None, true), BudgetedWait::DefaultPath);
                }
            }
        }
        // Lasting pipelines keep the default wait path.
        assert_eq!(budgeted_wait(true, false, false, b, true), BudgetedWait::DefaultPath);
        assert_eq!(budgeted_wait(true, true, false, b, true), BudgetedWait::DefaultPath);
        // Non-lasting quad_mask variants skip spending wait budget (base fallback).
        assert_eq!(budgeted_wait(false, true, false, b, true), BudgetedWait::SkipQuadVariant);
        assert_eq!(budgeted_wait(false, true, true, b, true), BudgetedWait::SkipQuadVariant);
        // Normal non-lasting pipelines spend budget once, then fall back to DefaultPath.
        assert_eq!(
            budgeted_wait(false, false, false, b, true),
            BudgetedWait::Wait(Duration::from_millis(8))
        );
        assert_eq!(budgeted_wait(false, false, true, b, true), BudgetedWait::DefaultPath);
    }

    #[test]
    fn quad_mask_variants_stay_resident_only_while_commit_headroom_holds() {
        assert!(keeps_quad_variant(true, false));
        // Low Windows commit headroom pauses their retention, as the drawn pipelines'.
        assert!(!keeps_quad_variant(true, true));
        assert!(!keeps_quad_variant(false, false));
        assert!(!keeps_quad_variant(false, true));
    }

    #[test]
    fn quad_mask_variants_are_not_waited_for_by_default() {
        let b = Some(Duration::from_millis(8));
        for budget in [None, b] {
            for dropped_once in [false, true] {
                assert_eq!(budgeted_wait(false, true, dropped_once, budget, false), BudgetedWait::SkipQuadVariant);
                // A lasting variant (a bake target) keeps the default wait.
                assert_eq!(budgeted_wait(true, true, dropped_once, budget, false), BudgetedWait::DefaultPath);
            }
        }
        // Other pipelines are unchanged by it.
        assert_eq!(budgeted_wait(false, false, false, None, false), BudgetedWait::DefaultPath);
        assert_eq!(budgeted_wait(true, false, false, None, false), BudgetedWait::DefaultPath);
        assert_eq!(
            budgeted_wait(false, false, false, b, false),
            BudgetedWait::Wait(Duration::from_millis(8))
        );
    }

    #[test]
    fn startup_policy() {
        use Warmup::*;
        assert_eq!(warmup_mode(None, true, false, 64 << 30), Compact);
        assert_eq!(warmup_mode(None, true, true, (32 << 30) - 1), Compact);
        assert_eq!(warmup_mode(None, true, true, 32 << 30), Full);
        assert_eq!(warmup_mode(None, false, true, 64 << 30), Off);
        assert_eq!(warmup_mode(Some("1 "), false, false, 0), Full);
        assert_eq!(warmup_mode(Some("0"), true, true, 64 << 30), Off);
        assert_eq!(warmup_mode(Some("compact"), true, true, 64 << 30), Compact);
    }

    #[test]
    fn selective_async_pso_only_skips_non_lasting_depth_tested_geometry() {
        assert!(!should_async_skip_geometry(false, false, true));
        assert!(should_async_skip_geometry(true, false, true));
        assert!(!should_async_skip_geometry(true, false, false));
        assert!(!should_async_skip_geometry(true, true, true));
        assert!(!should_async_skip_geometry(true, true, false));
    }

    #[test]
    fn queue_prioritizes_requested_then_hot_compute_then_compute_then_graphics() {
        let mut q = Queue::new();
        let g = Arc::new(Pending::new(vec![super::super::shader("pixel", b"g-tier0-test")], None));
        let c = Arc::new(Pending::new(vec![super::super::shader("compute", b"c-tier0-test")], None));
        let hc = Arc::new(Pending::new(vec![super::super::shader("compute", b"hc-tier0-test")], None));
        let r = Arc::new(Pending::new(vec![super::super::shader("pixel", b"r-tier0-test")], None));

        assert_eq!(q.push(&g, QUEUED), Some(true));
        assert_eq!(q.push(&c, QUEUED), Some(true));
        assert_eq!(q.push(&hc, HOT_COMPUTE_QUEUED), Some(true));
        assert_eq!(q.push(&r, REQUESTED), Some(true));

        assert!(Arc::ptr_eq(&q.pop(0).unwrap(), &r));
        assert!(Arc::ptr_eq(&q.pop(0).unwrap(), &hc));
        assert!(Arc::ptr_eq(&q.pop(0).unwrap(), &c));
        assert!(Arc::ptr_eq(&q.pop(0).unwrap(), &g));
        assert!(q.pop(0).is_none());
    }

    #[test]
    fn skip_startup_wait_skips_uncached_unused_psos() {
        // Default (queue_all_blobs = false): only hot compute + drawn graphics are queued at startup.
        assert_eq!(skip_startup_wait_priority(true, true, false, false, false, false), Some(HOT_COMPUTE_QUEUED));
        assert_eq!(skip_startup_wait_priority(true, true, false, true, false, false), Some(HOT_COMPUTE_QUEUED));
        assert_eq!(skip_startup_wait_priority(true, false, false, true, false, false), None);
        assert_eq!(skip_startup_wait_priority(true, false, false, false, false, false), None);

        assert_eq!(skip_startup_wait_priority(false, false, true, false, false, false), Some(QUEUED));
        assert_eq!(skip_startup_wait_priority(false, false, true, true, false, false), Some(QUEUED));
        assert_eq!(skip_startup_wait_priority(false, false, false, true, false, false), None);
        assert_eq!(skip_startup_wait_priority(false, false, false, true, true, false), None);
        assert_eq!(skip_startup_wait_priority(false, false, false, false, true, false), None);

        // Opt-in (LARP_SKIP_WAIT_QUEUE_ALL_BLOBS=1): restores queueing all on-disk blobs.
        assert_eq!(skip_startup_wait_priority(true, false, false, true, false, true), Some(QUEUED));
        assert_eq!(skip_startup_wait_priority(false, false, false, true, true, true), Some(QUEUED));
    }
}

pub(crate) fn is_live_3d() -> bool {
    !holding_input()
}
