//! Core 0/4/6 DPC/host isolation and MMCSS `"Games"` critical-path thread promotion
//! (ported from `opt-critical-path` `9b0c2f0`, keeping `56e8ad0` single-CCD `#1223` intact).
//!
//! On hosts with `>= 8` physical cores (`>= 16` logical processors in group 0,
//! e.g. 9800X3D 8C/16T):
//! - Core 0 (LPs 0-1) is treated as the Windows DPC/ISR sink and excluded from
//!   critical-path soft CPU sets (`SetThreadSelectedCpuSets`, zero-deadlock soft preference).
//! - Core N-1 (Core 7, LPs 14-15) is left out of critical-path soft sets for
//!   audio/IO/background work.
//! - Core N-2 (Core 6, LPs 12-13) is dedicated to Submit/Present (`ideal = Core 6 T0 / LP 12`)
//!   and excluded from `Render`/`Relay` soft CPU sets (`Cores 1-5`, `0x0FFC`).
//! - Distinct physical `T0` ideal processors keep `Main` (Core 1), `Render` (Core 4),
//!   `Relay` (Core 5), and `Submit` (Core 6) on separate physical cores.
//! - Each promoted critical thread registers MMCSS `"Games"` + `AVRT_PRIORITY_CRITICAL`
//!   (falling back to `THREAD_PRIORITY_HIGHEST`).

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::OnceLock;

use crate::modules::files::host;

pub(super) const MIN_PHYSICAL_CORES: usize = 8;
pub(super) const MIN_LOGICAL_PROCESSORS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CriticalSlot {
    Render,
    Relay,
    Submit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CpuSetEntry {
    pub(super) id: u32,
    pub(super) group: u16,
    pub(super) logical_processor: u8,
    pub(super) core_index: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CriticalIdealProcessors {
    pub(super) main_lp: u8,
    pub(super) render_lp: u8,
    pub(super) relay_lp: u8,
    pub(super) submit_lp: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CriticalPartition {
    /// Soft CPU Set IDs for `Main` / `Render` / `Relay`: Cores 1..N-2
    /// (`Cores 1-5`, `0x0FFC` on 8C/16T, excluding Core 0 DPCs, Core 6 Submit, Core 7).
    pub(super) critical_cpu_sets: Vec<u32>,
    pub(super) critical_mask: u64,
    /// Soft CPU Set IDs for `Submit` / `Present`: Cores 1..N-1
    /// (`Cores 1-6`, `0x3FFC` on 8C/16T, excluding Core 0 DPCs and Core 7, including Core 6).
    pub(super) critical_submit_cpu_sets: Vec<u32>,
    pub(super) critical_submit_mask: u64,
    pub(super) ideals: CriticalIdealProcessors,
}

impl CriticalPartition {
    pub(super) fn from_cpu_sets(entries: &[CpuSetEntry], allowed_mask: usize) -> Option<Self> {
        let mut by_core: BTreeMap<u8, Vec<(u8, u32)>> = BTreeMap::new();
        for entry in entries {
            if entry.group != 0 {
                continue;
            }
            let lp = usize::from(entry.logical_processor);
            if lp >= usize::BITS as usize || (allowed_mask >> lp) & 1 == 0 {
                continue;
            }
            by_core
                .entry(entry.core_index)
                .or_default()
                .push((entry.logical_processor, entry.id));
        }

        let mut physical_cores: Vec<(u8, Vec<(u8, u32)>)> = by_core
            .into_values()
            .filter_map(|mut lps| {
                lps.sort_unstable_by_key(|&(lp, _)| lp);
                let first_lp = lps.first()?.0;
                Some((first_lp, lps))
            })
            .collect();
        physical_cores.sort_unstable_by_key(|&(first_lp, _)| first_lp);

        let core_count = physical_cores.len();
        let lp_count: usize = physical_cores.iter().map(|(_, lps)| lps.len()).sum();
        if lp_count < MIN_LOGICAL_PROCESSORS || core_count < MIN_PHYSICAL_CORES {
            return None;
        }

        // Reserve last core (Core 7 on 8C/16T) for audio/IO; Cores 0..render_core_end for render/submit.
        let last_core_lps = &physical_cores[core_count - 1].1;
        let render_core_end = if last_core_lps.len() >= 2 {
            core_count - 1
        } else if core_count >= MIN_LOGICAL_PROCESSORS {
            core_count - 2
        } else {
            return None;
        };
        if render_core_end < 6 {
            return None;
        }

        let submit_core = render_core_end - 1; // Core 6 on 8C/16T
        let relay_core = render_core_end - 2; // Core 5 on 8C/16T
        let render_core = render_core_end - 3; // Core 4 on 8C/16T
        let main_core = 1; // Core 1 on 8C/16T

        let mut critical_cpu_sets = Vec::with_capacity(submit_core.saturating_sub(1) * 2);
        let mut critical_mask = 0u64;
        for (_, lps) in &physical_cores[1..submit_core] {
            for &(lp, id) in lps {
                critical_cpu_sets.push(id);
                if lp < 64 {
                    critical_mask |= 1u64 << lp;
                }
            }
        }

        let mut critical_submit_cpu_sets = Vec::with_capacity(render_core_end.saturating_sub(1) * 2);
        let mut critical_submit_mask = 0u64;
        for (_, lps) in &physical_cores[1..render_core_end] {
            for &(lp, id) in lps {
                critical_submit_cpu_sets.push(id);
                if lp < 64 {
                    critical_submit_mask |= 1u64 << lp;
                }
            }
        }

        let ideals = CriticalIdealProcessors {
            main_lp: physical_cores[main_core].1.first()?.0,
            render_lp: physical_cores[render_core].1.first()?.0,
            relay_lp: physical_cores[relay_core].1.first()?.0,
            submit_lp: physical_cores[submit_core].1.first()?.0,
        };

        if critical_cpu_sets.is_empty() || critical_submit_cpu_sets.is_empty() {
            return None;
        }

        Some(Self {
            critical_cpu_sets,
            critical_mask,
            critical_submit_cpu_sets,
            critical_submit_mask,
            ideals,
        })
    }
}


#[inline]
pub(super) const fn critical_path_opt_enabled() -> bool {
    true
}

/// Queries `GetSystemCpuSetInformation` for group 0 entries.
fn system_cpu_sets() -> Option<Vec<CpuSetEntry>> {
    #[repr(C)]
    struct RawCpuSetHeader {
        size: u32,
        ty: u32,
        id: u32,
        group: u16,
        logical_processor: u8,
        core_index: u8,
    }

    let get = host!(
        "kernel32.dll",
        "GetSystemCpuSetInformation":
            extern "system" fn(*mut u8, u32, *mut u32, *mut c_void, u32) -> i32
    );
    let mut len = 0u32;
    let _ = get(std::ptr::null_mut(), 0, &mut len, std::ptr::null_mut(), 0);
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    if get(buf.as_mut_ptr(), len, &mut len, std::ptr::null_mut(), 0) == 0 {
        return None;
    }
    let mut entries = Vec::new();
    let mut off = 0usize;
    let total = (len as usize).min(buf.len());
    while off + size_of::<RawCpuSetHeader>() <= total {
        // SAFETY: bounds checked above; `read_unaligned` handles arbitrary alignment.
        let hdr = unsafe { buf.as_ptr().add(off).cast::<RawCpuSetHeader>().read_unaligned() };
        let sz = hdr.size as usize;
        if sz < size_of::<RawCpuSetHeader>() || off + sz > total {
            break;
        }
        if hdr.ty == 0 {
            entries.push(CpuSetEntry {
                id: hdr.id,
                group: hdr.group,
                logical_processor: hdr.logical_processor,
                core_index: hdr.core_index,
            });
        }
        off += sz;
    }
    (!entries.is_empty()).then_some(entries)
}

fn process_allowed_mask() -> Option<usize> {
    let process = host!("kernel32.dll", "GetCurrentProcess": extern "system" fn() -> *mut c_void)();
    let get = host!(
        "kernel32.dll",
        "GetProcessAffinityMask": extern "system" fn(*mut c_void, *mut usize, *mut usize) -> i32
    );
    let (mut allowed, mut system) = (0usize, 0usize);
    (get(process, &mut allowed, &mut system) != 0 && allowed != 0).then_some(allowed)
}

fn cached_partition(bound_mask: Option<usize>) -> Option<&'static CriticalPartition> {
    static PART: OnceLock<Option<CriticalPartition>> = OnceLock::new();
    PART.get_or_init(|| {
        let allowed = bound_mask.or_else(process_allowed_mask)?;
        let entries = system_cpu_sets()?;
        let p = CriticalPartition::from_cpu_sets(&entries, allowed)?;
        tracing::info!(
            critical_mask = format_args!("{:#x}", p.critical_mask),
            critical_submit_mask = format_args!("{:#x}", p.critical_submit_mask),
            render_lp = p.ideals.render_lp,
            relay_lp = p.ideals.relay_lp,
            submit_lp = p.ideals.submit_lp,
            "[critical_path] Core 0/4/6 DPC & host isolation active"
        );
        Some(p)
    })
    .as_ref()
}

fn apply_soft_cpu_sets(thread: *mut c_void, ids: &[u32]) {
    if ids.is_empty() {
        return;
    }
    let set = host!(
        "kernel32.dll",
        "SetThreadSelectedCpuSets": extern "system" fn(*mut c_void, *const u32, u32) -> i32
    );
    let _ = set(thread, ids.as_ptr(), ids.len() as u32);
}

fn apply_ideal_processor(thread: *mut c_void, lp: u8) {
    #[repr(C)]
    struct ProcessorNumber {
        group: u16,
        number: u8,
        reserved: u8,
    }
    let set = host!(
        "kernel32.dll",
        "SetThreadIdealProcessorEx":
            extern "system" fn(*mut c_void, *const ProcessorNumber, *mut ProcessorNumber) -> i32
    );
    let ideal = ProcessorNumber { group: 0, number: lp, reserved: 0 };
    let _ = set(thread, &ideal, std::ptr::null_mut());
}

fn register_mmcss_games(thread: *mut c_void) {
    // UTF-16 "Games\0"
    const GAMES: [u16; 6] = [b'G' as u16, b'a' as u16, b'm' as u16, b'e' as u16, b's' as u16, 0];
    const AVRT_PRIORITY_CRITICAL: i32 = 2;
    const THREAD_PRIORITY_HIGHEST: i32 = 2;

    let mut task_index = 0u32;
    let register = host!(
        "avrt.dll",
        "AvSetMmThreadCharacteristicsW": extern "system" fn(*const u16, *mut u32) -> *mut c_void
    );
    let handle = register(GAMES.as_ptr(), &mut task_index);
    if !handle.is_null() {
        let set_pri = host!(
            "avrt.dll",
            "AvSetMmThreadPriority": extern "system" fn(*mut c_void, i32) -> i32
        );
        let _ = set_pri(handle, AVRT_PRIORITY_CRITICAL);
    } else {
        let set_pri = host!(
            "kernel32.dll",
            "SetThreadPriority": extern "system" fn(*mut c_void, i32) -> i32
        );
        let _ = set_pri(thread, THREAD_PRIORITY_HIGHEST);
    }
}

/// Promotes the current critical-path thread (`Render`, `Relay`, or `Submit`):
/// applies Core 0/4/6 soft CPU-set isolation, sets distinct physical `T0` ideal
/// processor, and registers MMCSS `"Games"` + `AVRT_PRIORITY_CRITICAL`.
pub(super) fn promote_current_thread(slot: CriticalSlot, bound_mask: Option<usize>) {
    if !critical_path_opt_enabled() {
        return;
    }
    let thread = host!("kernel32.dll", "GetCurrentThread": extern "system" fn() -> *mut c_void)();
    // Isolate CPU-set selection from MMCSS and ideal-processor preferences.
    static SOFT_SETS: OnceLock<bool> = OnceLock::new();
    let soft_sets = *SOFT_SETS.get_or_init(|| std::env::var_os("LARP_MMCSS_CPU_SETS").is_none_or(|v| v != "0"));
    if let Some(p) = cached_partition(bound_mask) {
        let (ids, ideal_lp) = match slot {
            CriticalSlot::Render => (&p.critical_cpu_sets, p.ideals.render_lp),
            CriticalSlot::Relay => (&p.critical_cpu_sets, p.ideals.relay_lp),
            CriticalSlot::Submit => (&p.critical_submit_cpu_sets, p.ideals.submit_lp),
        };
        if soft_sets {
            apply_soft_cpu_sets(thread, ids);
        }
        apply_ideal_processor(thread, ideal_lp);
    }
    register_mmcss_games(thread);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entries(physical_cores: usize, smt: bool) -> Vec<CpuSetEntry> {
        let threads_per_core = if smt { 2 } else { 1 };
        let mut out = Vec::with_capacity(physical_cores * threads_per_core);
        let mut lp = 0u8;
        for core in 0..physical_cores {
            for _ in 0..threads_per_core {
                out.push(CpuSetEntry {
                    id: 0x100 + u32::from(lp),
                    group: 0,
                    logical_processor: lp,
                    core_index: core as u8,
                });
                lp += 1;
            }
        }
        out
    }

    #[test]
    fn critical_partition_isolates_core0_core4_core6_on_8c16t() {
        let entries = make_entries(8, true);
        let p = CriticalPartition::from_cpu_sets(&entries, 0xFFFF)
            .expect("8C/16T must build critical partition");
        assert_eq!(p.critical_mask, 0x0FFC);
        assert_eq!(p.critical_submit_mask, 0x3FFC);
        assert_eq!(p.critical_mask & 0x0003, 0, "Core 0 excluded from Render/Relay");
        assert_eq!(p.critical_mask & 0x3000, 0, "Core 6 excluded from Render/Relay");
        assert_eq!(p.critical_submit_mask & 0x0003, 0, "Core 0 excluded from Submit");
        assert_eq!(p.ideals.main_lp, 2);
        assert_eq!(p.ideals.render_lp, 8);
        assert_eq!(p.ideals.relay_lp, 10);
        assert_eq!(p.ideals.submit_lp, 12);
    }

    #[test]
    fn critical_partition_skips_small_cpus_safely() {
        let entries_4c = make_entries(4, true);
        assert!(CriticalPartition::from_cpu_sets(&entries_4c, 0x00FF).is_none());
    }
}
