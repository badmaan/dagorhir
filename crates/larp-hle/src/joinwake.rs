//! `LARP_JOIN_WAKE_OPT=1`: when the title's main thread enters a
//! task-graph join (`TaskGraph_WaitAndReset`, `title+0x0509_8940`) whose graph
//! still has pending work, wakes sleeping job-pool workers for the jobs queued
//! in pools 0 and 1 (and spills pool 0 excess to its linked pool at `+0x28`),
//! calling the title's own `Job_PoolWakeWorkers` (`title+0x04da_4240`).
//!
//! Ported from `gimzzylarp 4.0` (`joinwake.rs`, GPL-3.0-or-later) without any
//! background reporter thread or heap allocations. Verified against the known
//! title BLAKE3 hash and exact code byte signatures before hooking.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};

use larp_loader::callhook::{self, Regs};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

const KNOWN_BLAKE3: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

const WAIT_RESET: usize = 0x0509_8940;
const WAIT_RESET_PROLOGUE: [u8; 5] = [0x56, 0x48, 0x83, 0xec, 0x20];

const CREATE_POOL: usize = 0x0582_cab0;
const CREATE_POOL_BYTES: [u8; 21] = [
    0x89, 0xc8, 0x49, 0x89, 0xd0, 0x89, 0xca, 0x48, 0x8d, 0x0d, 0x42, 0x32, 0x99, 0x01, 0x48, 0xc1, 0xe0, 0x06, 0x48,
    0x01, 0xc1,
];
const POOL_POP: usize = 0x04d9_d9f0;
const POOL_POP_BYTES: [u8; 33] = [
    0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x63, 0x79, 0x18, 0x48, 0x85, 0xff, 0x78, 0x44, 0x48, 0x69, 0xdf,
    0x08, 0x60, 0x00, 0x00, 0x48, 0x89, 0xce, 0x48, 0xff, 0xc7, 0x48, 0x8b, 0x4e, 0x08,
];
const QUEUE_EMPTY: usize = 0x04d9_da50;
const QUEUE_EMPTY_BYTES: [u8; 11] = [0x8b, 0x01, 0x8b, 0x49, 0x04, 0x39, 0xc8, 0x0f, 0x94, 0xc0, 0xc3];
const QUEUE_POP: usize = 0x04d9_da60;
const QUEUE_POP_BYTES: [u8; 15] = [
    0x8b, 0x41, 0x04, 0x41, 0x89, 0xc0, 0x89, 0xc2, 0x41, 0x81, 0xe0, 0xff, 0x07, 0x00, 0x00,
];
const SIGNAL_PENDING: usize = 0x04da_4200;
const SIGNAL_BYTES: [u8; 60] = [
    0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x89, 0xd6, 0x48, 0x89, 0xcf, 0x83, 0xc6, 0x0f, 0xc1, 0xee,
    0x04, 0x89, 0xf2, 0xe8, 0x28, 0x00, 0x00, 0x00, 0x2b, 0x77, 0x14, 0x85, 0xf6, 0x7e, 0x09, 0x48,
    0x8b, 0x4f, 0x28, 0x48, 0x85, 0xc9, 0x75, 0x07, 0x48, 0x83, 0xc4, 0x28, 0x5f, 0x5e, 0xc3, 0x89,
    0xf2, 0x48, 0x83, 0xc4, 0x28, 0x5f, 0x5e, 0xe9, 0x04, 0x00, 0x00, 0x00,
];
const WAKE_WORKERS: usize = 0x04da_4240;
const WAKE_BYTES: [u8; 150] = [
    0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x20, 0x8b, 0x71, 0x14, 0x48, 0x85, 0xf6,
    0x74, 0x79, 0x48, 0x8b, 0x01, 0x39, 0xf2, 0x49, 0x89, 0xf0, 0x0f, 0x4d, 0xd6, 0x49, 0xc1, 0xe0,
    0x06, 0x45, 0x31, 0xc9, 0x66, 0x66, 0x66, 0x2e, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x46, 0x8b, 0x54, 0x08, 0x10, 0x49, 0x83, 0xc1, 0x40, 0x44, 0x29, 0xd2, 0x4d, 0x39, 0xc8, 0x75,
    0xef, 0x85, 0xd2, 0x7e, 0x46, 0xbf, 0x01, 0x00, 0x00, 0x00, 0xbb, 0x10, 0x00, 0x00, 0x00, 0x48,
    0x8b, 0x01, 0x44, 0x8b, 0x04, 0x18, 0x45, 0x85, 0xc0, 0x75, 0x20, 0xc7, 0x04, 0x18, 0x01, 0x00,
    0x00, 0x00, 0xff, 0xca, 0x49, 0x89, 0xce, 0x48, 0x8b, 0x44, 0x18, 0x08, 0x89, 0xd5, 0x48, 0x89,
    0xc1, 0xe8, 0x7a, 0x16, 0x26, 0xfb, 0x4c, 0x89, 0xf1, 0x89, 0xea, 0x48, 0x39, 0xf7, 0x73, 0x0b,
    0x48, 0xff, 0xc7, 0x48, 0x83, 0xc3, 0x40, 0x85, 0xd2, 0x7f, 0xc4, 0x48, 0x83, 0xc4, 0x20, 0x5b,
    0x5d, 0x5f, 0x5e, 0x41, 0x5e, 0xc3,
];

/// Four pool objects (0x40 each) from `title+0x071b_fd00`.
const POOLS: usize = 0x071b_fd00;
const POOL_STRIDE: usize = 0x40;
/// World join's return address (`World_JoinGraphUpdate`, call at `title+0x0067_b774`): main thread.
const MAIN_JOIN_RET: u64 = 0x0067_b779;

static BASE: AtomicUsize = AtomicUsize::new(0);
static MAIN_TID: AtomicU32 = AtomicU32::new(0);
static WAKE_ALL: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy)]
struct PoolState {
    n: u32,
    busy: u32,
    queued: u32,
}

#[inline]
fn pool_addr(base: usize, i: usize) -> usize {
    base + POOLS + i * POOL_STRIDE
}

#[inline]
fn queued_from(cursors: &[(u32, u32)]) -> u32 {
    cursors
        .iter()
        .map(|&(push, pop)| push.wrapping_sub(pop))
        .filter(|&d| d <= 2048)
        .sum()
}

fn state(base: usize, i: usize) -> Option<PoolState> {
    if i > 3 {
        return None;
    }
    let p = pool_addr(base, i);
    // SAFETY: pool objects live in image `.data` (verified at install).
    unsafe {
        let workers = (p as *const usize).read_volatile();
        let queues = ((p + 8) as *const usize).read_volatile();
        let index = ((p + 0x10) as *const u32).read_volatile();
        let n = ((p + 0x14) as *const u32).read_volatile();
        let levels = ((p + 0x18) as *const i32).read_volatile();
        if workers == 0
            || queues == 0
            || index as usize != i
            || !(1..=64).contains(&n)
            || !(0..16).contains(&levels)
        {
            return None;
        }
        let busy = (0..n as usize)
            .map(|k| ((workers + k * 0x40 + 0x10) as *const u32).read_volatile().min(1))
            .sum();
        let mut cursors = [(0u32, 0u32); 16];
        for (l, c) in cursors.iter_mut().enumerate().take(levels as usize + 1) {
            let q = queues + l * 0x6008;
            *c = ((q as *const u32).read_volatile(), ((q + 4) as *const u32).read_volatile());
        }
        Some(PoolState {
            n,
            busy,
            queued: queued_from(&cursors[..levels as usize + 1]),
        })
    }
}

type WakeFn = unsafe extern "C" fn(u64, u32);

#[inline]
fn title_wake(base: usize, pool: usize, ask: u32) {
    // SAFETY: `WAKE_WORKERS` bytes verified whole at install; `pool` checked by `state`.
    unsafe {
        let f: WakeFn = std::mem::transmute::<usize, WakeFn>(base + WAKE_WORKERS);
        f(pool as u64, ask);
    }
}

unsafe extern "C" fn on_wait_reset(regs: *mut Regs) {
    let (graph, ret) = unsafe { ((*regs).rcx, (*regs).ret) };
    if graph == 0 {
        return;
    }
    let base = BASE.load(Relaxed);
    if base == 0 {
        return;
    }
    // SAFETY: plain Windows TID query.
    let tid = unsafe { GetCurrentThreadId() };
    let main = MAIN_TID.load(Relaxed);
    if main == 0 {
        if ret.wrapping_sub(base as u64) == MAIN_JOIN_RET {
            MAIN_TID.store(tid, Relaxed);
        } else {
            return;
        }
    } else if main != tid {
        return;
    }
    // SAFETY: `graph` is the live `TaskGraph` pointer passed in `rcx`.
    let (count, nodes) = unsafe {
        (
            ((graph as usize + 0x48) as *const u32).read_volatile(),
            ((graph as usize + 0xb0) as *const u32).read_volatile(),
        )
    };
    if count == 0 || nodes == 0 {
        return;
    }
    let _zone = larp_tracy::zone_fine!("title: wake queued work at task-graph join");
    let wake_all = WAKE_ALL.load(Relaxed);
    let mut plan = [(0usize, 0u32); 3];
    let s = [state(base, 0), state(base, 1)];
    for i in 0..2 {
        if let Some(p) = s[i] {
            let ask = if wake_all { p.n } else { (p.busy + p.queued).min(p.n) };
            if ask > p.busy {
                plan[i] = (pool_addr(base, i), ask);
            }
        }
    }
    if !wake_all
        && let Some(p) = s[0]
    {
        let excess = (p.busy + p.queued).saturating_sub(p.n);
        if excess > 0 {
            // SAFETY: pool 0 verified live by `state`.
            let link = unsafe { ((pool_addr(base, 0) + 0x28) as *const usize).read_volatile() };
            if link != 0
                && let Some(k) = (1..4).find(|&k| pool_addr(base, k) == link)
                && let Some(q) = state(base, k)
            {
                let ask = (q.busy + excess).min(q.n);
                if ask > q.busy {
                    if k == 1 && plan[1].0 != 0 {
                        plan[1].1 = plan[1].1.max(ask);
                    } else {
                        plan[2] = (link, ask);
                    }
                }
            }
        }
    }
    for (pool, ask) in plan {
        if pool != 0 {
            title_wake(base, pool, ask);
        }
    }
}

unsafe fn bytes_are(at: usize, expected: &[u8]) -> bool {
    // SAFETY: caller ensures `[at..at + expected.len()]` is inside the mapped title image.
    unsafe { std::slice::from_raw_parts(at as *const u8, expected.len()) == expected }
}

fn parse_enabled(opt: Option<&str>, legacy: Option<&str>) -> Option<bool> {
    if let Some(raw) = opt {
        let s = raw.trim().to_ascii_lowercase();
        if matches!(s.as_str(), "0" | "false" | "off" | "no") {
            return None;
        }
        return match s.as_str() {
            "1" | "true" | "on" | "yes" => Some(false),
            "all" => Some(true),
            _ => None,
        };
    }
    legacy.and_then(|raw| parse_enabled(Some(raw), None))
}

/// Installs the `TaskGraph_WaitAndReset` job-worker wake hook if enabled
/// (`LARP_JOIN_WAKE_OPT=1`).
///
/// # Safety
/// `base` is the mapped title image and no title code runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    let Some(wake_all) = parse_enabled(
        std::env::var("LARP_JOIN_WAKE_OPT").ok().as_deref(),
        std::env::var("LARP_JOIN_WAKE").ok().as_deref(),
    ) else {
        return;
    };
    if !blake3_hex.eq_ignore_ascii_case(KNOWN_BLAKE3) {
        return;
    }
    let checks: &[(&str, usize, &[u8])] = &[
        ("create_pool", CREATE_POOL, &CREATE_POOL_BYTES),
        ("pool_pop", POOL_POP, &POOL_POP_BYTES),
        ("queue_empty", QUEUE_EMPTY, &QUEUE_EMPTY_BYTES),
        ("queue_pop", QUEUE_POP, &QUEUE_POP_BYTES),
        ("signal_pending", SIGNAL_PENDING, &SIGNAL_BYTES),
        ("wake_workers", WAKE_WORKERS, &WAKE_BYTES),
    ];
    for &(name, off, expected) in checks {
        if !unsafe { bytes_are(base + off, expected) } {
            tracing::warn!(name, offset = format_args!("{off:#x}"), "join wake: unexpected bytes; skipped");
            return;
        }
    }
    BASE.store(base, Relaxed);
    WAKE_ALL.store(wake_all, Relaxed);
    match unsafe { callhook::hook_entry(base + WAIT_RESET, &WAIT_RESET_PROLOGUE, on_wait_reset) } {
        Ok(()) => tracing::info!(
            wake_all,
            "join wake (LARP_JOIN_WAKE_OPT=1): hooked TaskGraph_WaitAndReset at title+{WAIT_RESET:#x}"
        ),
        Err(e) => {
            BASE.store(0, Relaxed);
            tracing::warn!("join wake (LARP_JOIN_WAKE_OPT=1): hook failed ({e}); skipped");
        }
    }
}
