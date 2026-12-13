use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D12::*;

const MAX_TEXTURE_BYTES: u64 = 16 << 20;
const MAX_READY: usize = 8;
const MAX_RECENT: usize = 64;
const MAX_AGE: Duration = Duration::from_secs(5);
const BURST_TEXTURE_BYTES: u64 = 256 << 10;
const BURST_READY_PER_KEY: usize = 3;
const BC1_BURST_READY: usize = 8;
const BC1_BURST_RESERVE: usize = MAX_READY + BC1_BURST_READY - BURST_READY_PER_KEY;
const BC3_RESERVED: usize = 3;
const RGBA_TARGET_BYTES: u64 = 4 << 20;
const SLOW_CREATE: Duration = Duration::from_millis(8);
const CREATE_BACKOFF: Duration = Duration::from_millis(250);
static BACKOFF_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static FOREGROUND_CREATES: AtomicU64 = AtomicU64::new(0);

fn clock_ms(now: Instant) -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    now.saturating_duration_since(*EPOCH.get_or_init(|| now)).as_millis() as u64
}

fn may_create() -> bool {
    let until = BACKOFF_UNTIL_MS.load(Ordering::Relaxed);
    until == 0 || clock_ms(Instant::now()) >= until
}

/// Only owned data crosses to the worker. A match includes the complete host
/// description, clear value, and initial layout. No title object is retained.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Key {
    pub(super) desc: D3D12_RESOURCE_DESC1,
    pub(super) clear: Option<[u32; 5]>,
    pub(super) layout: D3D12_BARRIER_LAYOUT,
}

struct Ready {
    key: Key,
    texture: ID3D12Resource,
    bytes: u64,
    made: Instant,
}

#[derive(Default)]
struct State {
    recent: Vec<(Key, Instant, u64)>,
    pending: Vec<(Key, usize)>,
    ready: Vec<Ready>,
    // The first observed key matching the recurring BC1 stall.
    pinned_bc1: Option<(Key, u64)>,
    pinned_rgba_target: Option<(Key, u64)>,
    hinted_rgba_target: Option<Key>,
    pinned_bc3: Option<(Key, u64)>,
}

struct Request {
    key: Key,
    bytes: u64,
    count: usize,
}

struct Pool {
    state: &'static Mutex<State>,
    send: mpsc::SyncSender<Request>,
    refill: bool,
    bc1_burst: bool,
    keep_bc1: bool,
    isolate_bc1: bool,
    keep_rgba_target: bool,
    keep_bc3: bool,
}

fn is_streaming_burst(key: Key, bytes: u64) -> bool {
    key.desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && key.desc.Width == 256
        && key.desc.Height == 256
        && key.desc.DepthOrArraySize == 1
        && key.desc.MipLevels == 9
        && key.desc.Flags == D3D12_RESOURCE_FLAG_NONE
        && key.desc.SampleDesc.Count == 1
        && key.clear.is_none()
        && bytes <= BURST_TEXTURE_BYTES
}

fn is_bc1_burst(key: Key, bytes: u64) -> bool {
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_BC1_UNORM;
    key.desc.Format == DXGI_FORMAT_BC1_UNORM && is_streaming_burst(key, bytes)
}

fn is_rgba_target(key: Key, bytes: u64) -> bool {
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM;
    key.desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && key.desc.Width == 1024
        && key.desc.Height == 1024
        && key.desc.DepthOrArraySize == 1
        && key.desc.MipLevels == 1
        && key.desc.Format == DXGI_FORMAT_R8G8B8A8_UNORM
        && key.desc.Flags == D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
        && key.desc.SampleDesc.Count == 1
        && key.layout == D3D12_BARRIER_LAYOUT_GENERIC_READ
        && bytes == RGBA_TARGET_BYTES
}

impl Pool {
    fn remember_bc1(&self, state: &mut State, key: Key, bytes: u64) -> bool {
        if !self.keep_bc1 || key.layout != D3D12_BARRIER_LAYOUT_GENERIC_READ || !is_bc1_burst(key, bytes) {
            return false;
        }
        let (pinned, _) = state.pinned_bc1.get_or_insert_with(|| {
            tracing::info!(bytes, layout = key.layout.0, "title textures: keeping the observed BC1 reserve");
            (key, bytes)
        });
        *pinned == key
    }

    fn remember_rgba_target(&self, state: &mut State, key: Key, bytes: u64) -> bool {
        if !self.keep_rgba_target || !is_rgba_target(key, bytes) {
            return false;
        }
        let (pinned, _) = state.pinned_rgba_target.get_or_insert_with(|| {
            tracing::info!(bytes, layout = key.layout.0, "title textures: keeping the observed RGBA render target reserve");
            (key, bytes)
        });
        *pinned == key
    }

    fn remember_bc3(&self, state: &mut State, key: Key, bytes: u64) -> bool {
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_BC3_UNORM_SRGB;
        if !self.keep_bc3 || key.desc.Format != DXGI_FORMAT_BC3_UNORM_SRGB
            || key.layout != D3D12_BARRIER_LAYOUT_GENERIC_READ || !is_streaming_burst(key, bytes)
        {
            return false;
        }
        let (pinned, _) = state.pinned_bc3.get_or_insert_with(|| {
            tracing::info!(bytes, layout = key.layout.0, "title textures: keeping the observed BC3 reserve");
            (key, bytes)
        });
        *pinned == key
    }

    fn replenish(&self, state: &mut State, key: Key, bytes: u64) {
        if !may_create() || state.pending.iter().any(|&(pending, _)| pending == key) {
            return;
        }
        let bc3 = state.pinned_bc3.map(|(pinned, _)| pinned);
        let dedicated_bc3 = bc3 == Some(key);
        let bc1 = self.bc1_burst && is_bc1_burst(key, bytes);
        let desired = if dedicated_bc3 {
            BC3_RESERVED
        } else if bc1 {
            BC1_BURST_READY
        } else if self.refill && bytes <= BURST_TEXTURE_BYTES {
            BURST_READY_PER_KEY
        } else {
            1
        };
        let existing = state.ready.iter().filter(|r| r.key == key).count();
        let reserved = state.ready.len() + state.pending.iter().map(|&(_, count)| count).sum::<usize>();
        let reserved = if let Some(bc3) = bc3 {
            let bc3_ready = state.ready.iter().filter(|r| r.key == bc3).count();
            let bc3_pending = state.pending.iter().find(|(key, _)| *key == bc3).map_or(0, |&(_, n)| n);
            reserved - bc3_ready - bc3_pending
        } else {
            reserved
        };
        let capacity = if bc1 { BC1_BURST_RESERVE } else { MAX_READY };
        let pinned = state.pinned_bc1.map(|(pinned, _)| pinned);
        let mut room = if dedicated_bc3 {
            BC3_RESERVED
        } else if self.isolate_bc1 && pinned != Some(key) {
            // Keep eight slots available for the pinned key, including
            // before its first observation. Pending requests use the same cap.
            let pinned_ready = state.ready.iter().filter(|r| Some(r.key) == pinned).count();
            let pinned_pending = state.pending.iter().find(|(k, _)| Some(*k) == pinned).map_or(0, |&(_, n)| n);
            let other = reserved.saturating_sub(pinned_ready + pinned_pending);
            (BC1_BURST_RESERVE - BC1_BURST_READY).saturating_sub(other)
        } else {
            capacity.saturating_sub(reserved)
        };
        // Keep one additional slot outside the shared reserve so sustained
        // BC1 refills cannot prevent the matching render target from being made.
        if state.pinned_rgba_target.is_some_and(|(target, _)| target == key)
            || (state.pinned_rgba_target.is_none() && state.hinted_rgba_target == Some(key))
        {
            let shared_capacity = if self.bc1_burst { BC1_BURST_RESERVE } else { MAX_READY };
            room = (shared_capacity + 1).saturating_sub(reserved);
        }
        let count = desired.saturating_sub(existing).min(room);
        if count != 0 && self.send.try_send(Request { key, bytes, count }).is_ok() {
            state.pending.push((key, count));
        }
    }
}

fn backoff_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_TEX_PRECREATE_BACKOFF").is_none_or(|v| v == "1");
        tracing::info!(on, "title textures: back off reserve after a slow allocation");
        on
    })
}

fn foreground_preferred() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_TEX_PRECREATE_FOREGROUND_FIRST").is_none_or(|v| v == "1");
        tracing::info!(on, "title textures: reserve defers to foreground creates");
        on
    })
}

pub(super) struct ForegroundCreate {
    started: Option<Instant>,
    counted: bool,
}

impl Drop for ForegroundCreate {
    fn drop(&mut self) {
        end_timed_create(self.started);
        if self.counted {
            FOREGROUND_CREATES.fetch_sub(1, Ordering::Release);
        }
    }
}

pub(super) fn begin_foreground_create() -> Option<ForegroundCreate> {
    POOL.get()?.as_ref()?;
    let counted = foreground_preferred();
    if counted {
        FOREGROUND_CREATES.fetch_add(1, Ordering::AcqRel);
    }
    let started = backoff_enabled().then(Instant::now);
    (counted || started.is_some()).then_some(ForegroundCreate { started, counted })
}

fn end_timed_create(started: Option<Instant>) {
    let Some(started) = started else { return };
    let now = Instant::now();
    if now.saturating_duration_since(started) >= SLOW_CREATE {
        let _zone = larp_tracy::zone!("host texture: back off committed texture reserve");
        BACKOFF_UNTIL_MS.fetch_max(clock_ms(now) + CREATE_BACKOFF.as_millis() as u64, Ordering::Relaxed);
    }
}

static POOL: OnceLock<Option<Pool>> = OnceLock::new();

fn pool() -> Option<&'static Pool> {
    POOL.get_or_init(|| {
        if !std::env::var_os("LARP_TEX_PRECREATE_COMMITTED").is_none_or(|v| v == "1") {
            return None;
        }
        let refill = std::env::var_os("LARP_TEX_PRECREATE_REFILL").is_none_or(|v| v == "1");
        let bc1_burst = refill && std::env::var_os("LARP_TEX_PRECREATE_BC1_BURST").is_none_or(|v| v == "1");
        let keep_bc1 = bc1_burst && std::env::var_os("LARP_TEX_PRECREATE_KEEP_BC1").is_none_or(|v| v == "1");
        let isolate_bc1 = keep_bc1 && std::env::var_os("LARP_TEX_PRECREATE_ISOLATE_BC1").is_some_and(|v| v == "1");
        let keep_rgba_target = refill && std::env::var_os("LARP_TEX_PRECREATE_KEEP_RGBA_TARGET").is_some_and(|v| v == "1");
        let keep_bc3 = refill && std::env::var_os("LARP_TEX_PRECREATE_KEEP_BC3").is_some_and(|v| v == "1");
        let state: &'static Mutex<State> = Box::leak(Box::new(Mutex::new(State::default())));
        let (send, receive) = mpsc::sync_channel(2);
        std::thread::Builder::new()
            .name("larp-tex-precreate".into())
            .spawn(move || run(state, receive, bc1_burst, keep_rgba_target, keep_bc3))
            .ok()?;
        tracing::info!(
            refill, bc1_burst, keep_bc1, isolate_bc1, keep_rgba_target, keep_bc3,
            "title textures: precreate unused committed resources of recurring shapes"
        );
        Some(Pool { state, send, refill, bc1_burst, keep_bc1, isolate_bc1, keep_rgba_target, keep_bc3 })
    })
    .as_ref()
}

pub(super) fn take(key: Key) -> Option<(ID3D12Resource, u64)> {
    let pool = pool()?;
    let mut state = pool.state.try_lock().ok()?;
    let now = Instant::now();
    let index = state
        .ready
        .iter()
        .position(|r| r.key == key && ready_is_current(r, pinned_keys(&state), now))?;
    let ready = state.ready.swap_remove(index);
    let _zone = larp_tracy::zone!("host texture: take precreated committed texture", "format={} bytes={}", key.desc.Format.0, ready.bytes);
    if state.hinted_rgba_target == Some(key) {
        pool.remember_rgba_target(&mut state, key, ready.bytes);
        state.hinted_rgba_target = None;
    }
    if pool.refill && (ready.bytes <= BURST_TEXTURE_BYTES || state.pinned_rgba_target.is_some_and(|(pinned, _)| pinned == key)) {
        pool.replenish(&mut state, key, ready.bytes);
    }
    Some((ready.texture, ready.bytes))
}

pub(super) fn observe(key: Key, bytes: u64) {
    if bytes == 0 || bytes > MAX_TEXTURE_BYTES {
        return;
    }
    let Some(pool) = pool() else { return };
    let Ok(mut state) = pool.state.try_lock() else {
        return;
    };
    let now = Instant::now();
    let repeated = if let Some((_, last, size)) = state.recent.iter_mut().find(|(old, _, _)| *old == key) {
        let repeated = now.duration_since(*last) <= MAX_AGE;
        *last = now;
        *size = bytes;
        repeated
    } else {
        if state.recent.len() == MAX_RECENT {
            let oldest = state
                .recent
                .iter()
                .enumerate()
                .min_by_key(|(_, (_, at, _))| at)
                .map(|(i, _)| i)
                .unwrap();
            state.recent.swap_remove(oldest);
        }
        state.recent.push((key, now, bytes));
        false
    };
    if pool.remember_bc1(&mut state, key, bytes) || pool.remember_rgba_target(&mut state, key, bytes)
        || pool.remember_bc3(&mut state, key, bytes) || repeated
    {
        pool.replenish(&mut state, key, bytes);
    }
}

/// A title object exists before its first host bind. Use that lead time to
/// refill a recently observed exact key, without running a driver call here.
pub(super) fn hint(key: Key) {
    let Some(pool) = pool() else { return };
    let Ok(mut state) = pool.state.try_lock() else { return };
    let now = Instant::now();
    if let Some(&(_, _, bytes)) = state.recent.iter().find(|&&(recent, at, _)| {
        recent == key && now.duration_since(at) <= MAX_AGE
    }) {
        let _zone = larp_tracy::zone!("host texture: hint committed texture before bind");
        pool.replenish(&mut state, key, bytes);
    }
}

pub(super) fn rgba_hint_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_TEX_PRECREATE_RGBA_AT_CREATION").is_some_and(|v| v == "1"))
}

pub(super) fn hint_rgba_target(key: Key) {
    if !is_rgba_target(key, RGBA_TARGET_BYTES) {
        return;
    }
    let Some(pool) = pool() else { return };
    if !pool.keep_rgba_target {
        return;
    }
    let Ok(mut state) = pool.state.try_lock() else { return };
    if let Some((target, _)) = state.pinned_rgba_target {
        if target != key {
            return;
        }
    } else {
        if let Some(target) = state.hinted_rgba_target
            && target != key
            && (state.ready.iter().any(|ready| ready.key == target)
                || state.pending.iter().any(|&(pending, _)| pending == target))
        {
            return;
        }
        state.hinted_rgba_target = Some(key);
    }
    let _zone = larp_tracy::zone!("host texture: hint RGBA render target at title creation");
    // The pinned spare is established only after the normal committed path
    // has seen the key or has actually claimed this speculative resource.
    pool.replenish(&mut state, key, RGBA_TARGET_BYTES);
}

fn ready_is_current(ready: &Ready, pinned: [Option<(Key, u64)>; 3], now: Instant) -> bool {
    pinned.into_iter().flatten().any(|(key, _)| key == ready.key)
        || now.duration_since(ready.made) <= MAX_AGE
}

fn pinned_keys(state: &State) -> [Option<(Key, u64)>; 3] {
    [state.pinned_bc1, state.pinned_rgba_target, state.pinned_bc3]
}

fn run(state: &Mutex<State>, receive: mpsc::Receiver<Request>, bc1_burst: bool, keep_rgba_target: bool, keep_bc3: bool) {
    // Lower priority than ready title recording and texture detiling work.
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: operates on this thread's pseudo-handle.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    let backoff = backoff_enabled();
    let foreground_first = foreground_preferred();
    loop {
        let request = receive.recv_timeout(Duration::from_secs(1));
        let now = Instant::now();
        let headroom = crate::cardmem::figures().is_some_and(|f| {
            let reserve = MAX_TEXTURE_BYTES * MAX_READY as u64
                + if bc1_burst { BURST_TEXTURE_BYTES * (BC1_BURST_RESERVE - MAX_READY) as u64 } else { 0 }
                + if keep_rgba_target { RGBA_TARGET_BYTES } else { 0 }
                + if keep_bc3 { BURST_TEXTURE_BYTES * BC3_RESERVED as u64 } else { 0 };
            f.used.saturating_add(reserve) <= f.target()
        });
        let stale = {
            let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
            let pinned = pinned_keys(&state);
            state
                .ready
                .extract_if(.., |r| !headroom || !ready_is_current(r, pinned, now))
                .collect::<Vec<_>>()
        };
        drop(stale);
        let Request { key, bytes, count } = match request {
            Ok(v) => v,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Recover an empty reserve after a backoff or low-headroom
                // interval even when no new title texture has arrived.
                if headroom && let Some(Some(pool)) = POOL.get() && (pool.keep_bc1 || pool.keep_rgba_target || pool.keep_bc3) {
                    let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
                    let pinned = pinned_keys(&state);
                    for (key, bytes) in pinned.into_iter().flatten() {
                        pool.replenish(&mut state, key, bytes);
                    }
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        if headroom {
            for _ in 0..count {
                if foreground_first && FOREGROUND_CREATES.load(Ordering::Acquire) != 0 {
                    let _zone = larp_tracy::zone!("host texture: defer reserve during foreground creation");
                    break;
                }
                let started = if backoff {
                    if !may_create() {
                        break;
                    }
                    Some(Instant::now())
                } else {
                    None
                };
                let ready = make(key, bytes);
                end_timed_create(started);
                let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
                let Some(ready) = ready else { break };
                if let Some((_, remaining)) = state.pending.iter_mut().find(|(pending, _)| *pending == key) {
                    *remaining -= 1;
                }
                state.ready.push(ready);
            }
        }
        state.lock().unwrap_or_else(|e| e.into_inner()).pending.retain(|(pending, _)| *pending != key);
    }
}

fn make(key: Key, bytes: u64) -> Option<Ready> {
    let device = crate::host::host()?.device10()?;
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let mut texture = None;
    let _zone = larp_tracy::zone!("host texture: precreate committed texture", "format={} bytes={bytes}", key.desc.Format.0);
    // SAFETY: same description, layout, clear value and flags as the
    // synchronous allocation. No command ever accesses this resource here.
    unsafe {
        device.CreateCommittedResource3(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &key.desc,
            key.layout,
            key.clear.as_ref().map(|v| std::ptr::from_ref(v).cast()),
            None::<&ID3D12ProtectedResourceSession>,
            None,
            &mut texture,
        )
    }
    .ok()?;
    let texture = texture?;
    let bytes =
        crate::hostmem::committed_with_bytes(crate::hostmem::Pool::Textures, &heap, &texture)
            .unwrap_or(bytes);
    Some(Ready {
        key,
        texture,
        bytes,
        made: Instant::now(),
    })
}
