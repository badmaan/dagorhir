//! NVIDIA's legacy mapped shader cache can occupy the title's working set
//! after device creation. Adapted from GIMZZY's driver-cache trim.

use std::time::Instant;

use windows_sys::Win32::Foundation::{ERROR_NOT_LOCKED, GetLastError, HANDLE};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, VirtualQuery, VirtualUnlock,
};
use windows_sys::Win32::System::ProcessStatus::{
    K32GetMappedFileNameW, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const PIECE: usize = 64 << 20;

fn cache_file(process: HANDLE, address: usize) -> Option<String> {
    let mut path = [0u16; 1024];
    // SAFETY: the buffer has room for the specified number of UTF-16 units.
    let length = unsafe { K32GetMappedFileNameW(process, address as *const _, path.as_mut_ptr(), path.len() as u32) } as usize;
    if length == 0 || length >= path.len() - 1 {
        return None;
    }
    let path = String::from_utf16_lossy(&path[..length]).to_ascii_lowercase();
    let (folder, file) = path.rsplit_once('\\')?;
    (folder.ends_with("\\nvidia\\dxcache") && file.ends_with(".nvph")).then_some(path)
}

fn region(address: usize) -> Option<MEMORY_BASIC_INFORMATION> {
    let mut result: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the query reads metadata only and writes one sized result.
    (unsafe { VirtualQuery(address as *const _, &mut result, size_of_val(&result)) } != 0).then_some(result)
}

fn working_set(process: HANDLE) -> Option<usize> {
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: this process's live handle and a sized output buffer.
    (unsafe { K32GetProcessMemoryInfo(process, &mut counters, counters.cb) } != 0)
        .then_some(counters.WorkingSetSize)
}

/// Run after the first device creation and before title pipeline creation.
/// The file and its mapping stay in place for subsequent shader-cache hits.
pub(crate) fn after_device_create() {
    let mode = std::env::var_os("LARP_NVIDIA_STARTUP_CACHE_TRIM");
    let trim = mode.as_deref().is_some_and(|value| value == "1");
    if !trim && !mode.as_deref().is_some_and(|value| value == "report") {
        return;
    }
    trim_mapping(trim, false);
}

/// Reclaim the mapping only after the title has joined its PSO queue.
/// The normal process-wide trim remains the fallback. Never infer that
/// pages were evicted merely because Windows accepted a request.
pub(crate) fn trim_after_pipelines() -> bool {
    std::env::var_os("LARP_NVIDIA_STARTUP_CACHE_TRIM").is_some_and(|value| value == "barrier")
        && larp_shader::emit::host_nvidia()
        && !crate::host::on_wine()
        && trim_mapping(true, true)
}

fn enough_reclaimed(before: Option<usize>, after: Option<usize>, available: Option<u64>) -> bool {
    // The downtown route warms about 12 GiB of title and private pages.
    // Only omit the broad trim when the resident set is already comparable
    // and there is enough free physical memory for the full warm pass.
    matches!((before, after, available), (Some(old), Some(new), Some(free))
        if old.saturating_sub(new) >= 8 << 30 && new <= 14 << 30 && free >= 16 << 30)
}

fn trim_mapping(trim: bool, at_barrier: bool) -> bool {
    let began = Instant::now();
    let process = unsafe { GetCurrentProcess() };
    let before = working_set(process);
    let available_before = crate::host::available_physical_ram();
    let (mut mapped, mut released, mut failed) = (0usize, 0usize, 0usize);
    let mut address = 0;
    let piece = if at_barrier { 256 << 20 } else { PIECE };
    'scan: while let Some(info) = region(address) {
        let base = info.BaseAddress as usize;
        let Some(end) = base.checked_add(info.RegionSize).filter(|end| *end > address) else { break };
        address = end;
        if info.Type != MEM_MAPPED || info.State != MEM_COMMIT {
            continue;
        }
        if at_barrier && info.RegionSize < 1 << 30 {
            continue;
        }
        let Some(file) = cache_file(process, base) else { continue };
        mapped += info.RegionSize;
        if !trim {
            continue;
        }
        for at in (base..end).step_by(piece) {
            if at_barrier && began.elapsed().as_secs() >= 5 {
                failed += 1;
                break 'scan;
            }
            let len = piece.min(end - at);
            // Recheck the full slice and its backing file before the operation.
            if !region(at).is_some_and(|now| {
                now.Type == MEM_MAPPED && now.State == MEM_COMMIT && now.AllocationBase == info.AllocationBase
                    && (now.BaseAddress as usize).saturating_add(now.RegionSize) >= at + len
            }) || cache_file(process, at).as_ref() != Some(&file) {
                failed += 1;
                break;
            }
            // SAFETY: a committed slice of the original file mapping in this process.
            // Windows removes the unlocked pages without modifying their contents.
            if unsafe { VirtualUnlock(at as *const _, len) } != 0 || unsafe { GetLastError() } == ERROR_NOT_LOCKED {
                released += len;
            } else {
                failed += 1;
            }
        }
    }
    let after = working_set(process);
    let available = crate::host::available_physical_ram();
    let selective = at_barrier && failed == 0 && released >= 8 << 30
        && enough_reclaimed(before, after, available) && crate::host::host_ram_ok();
    tracing::info!(
        at_barrier, selective,
        trim, mapped_mb = mapped >> 20, requested_trim_mb = released >> 20, failed,
        working_set_before_mb = before.map(|n| n >> 20),
        working_set_after_mb = after.map(|n| n >> 20),
        free_before_mb = available_before.map(|n| n >> 20),
        free_after_mb = available.map(|n| n >> 20),
        ms = began.elapsed().as_millis() as u64,
        "driver shader cache: start-of-game legacy mapping check, adapted from GIMZZY"
    );
    selective
}

/// Read ahead only in a large legacy driver mapping already opened by
/// NVIDIA in this process. The driver performs a mostly sequential scan
/// interleaved with CPU work during D3D12CreateDevice. PrefetchVirtualMemory
/// is a hint. It neither opens a file nor needs its contents to be valid.
pub(crate) fn prefetch_during_create(vendor: u32) -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
    use std::sync::{Arc, atomic::AtomicBool};
    if vendor != 0x10de {
        return None;
    }
    let wide = match std::env::var("LARP_NVIDIA_CREATE_READAHEAD").as_deref() {
        Ok("1") => false,
        Ok("2") => true,
        _ => return None,
    };
    if crate::host::on_wine() {
        return None;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let cancel = stop.clone();
    std::thread::Builder::new().name("larp-driver-readahead".into()).spawn(move || {
        ahead::run(&cancel, wide);
    }).ok()?;
    Some(stop)
}

mod ahead {
    use super::{cache_file, region};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY,
        PrefetchVirtualMemory, WIN32_MEMORY_RANGE_ENTRY,
    };
    use windows_sys::Win32::System::ProcessStatus::{K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    const MIB: usize = 1 << 20;
    // In the original trial 554 hints averaged 3 ms each and
    // covered only 8,864 of the observed 42,257 MiB in 29.8 s.
    // Amortize mapping and working-set queries on wide requests. Still
    // require observed progress and bound the distance from the driver.
    fn limits(wide: bool) -> (usize, usize) {
        if wide { (256, 512) } else { (16, 128) }
    }

    const TOTAL: usize = 64 * 1024;
    const SAMPLES: usize = 512;

    // Positions and lengths are in MiB. A run of four sampled pages must be
    // resident before treating them as the driver moving through this area.
    #[derive(Default)]
    struct Window {
        head: usize,
        issued: usize,
        total: usize,
    }

    impl Window {
        fn observe(&mut self, start: usize, valid: impl Iterator<Item = bool>) {
            let mut run = 0;
            for (i, hit) in valid.enumerate() {
                run = if hit { run + 1 } else { 0 };
                if run >= 4 {
                    self.head = self.head.max(start + i + 1);
                }
            }
        }

        fn next(&self, size: usize, wide: bool) -> Option<(usize, usize)> {
            let (chunk, lead) = limits(wide);
            if self.head == 0 {
                return None;
            }
            let at = self.issued.max(self.head);
            let end = size.min(self.head + lead);
            let len = end.saturating_sub(at).min(chunk).min(TOTAL - self.total);
            (len == chunk || (len > 0 && at + len == size)).then_some((at, len))
        }
    }

    fn eligible(info: &MEMORY_BASIC_INFORMATION) -> bool {
        info.State == MEM_COMMIT && info.Type == MEM_MAPPED
            && matches!(info.Protect, PAGE_READONLY | PAGE_READWRITE | PAGE_WRITECOPY)
    }

    struct Map {
        base: usize,
        allocation: usize,
        file: String,
        size: usize,
    }

    impl Map {
        fn find(process: HANDLE, stop: &AtomicBool) -> Option<Self> {
            let mut address = 0;
            while !stop.load(Ordering::Relaxed) {
                let info = region(address)?;
                let base = info.BaseAddress as usize;
                let end = base.checked_add(info.RegionSize)?;
                if end <= address {
                    break;
                }
                address = end;
                if eligible(&info) && info.RegionSize >= 1024 * MIB
                    && let Some(file) = cache_file(process, base)
                {
                    return Some(Self {
                        base,
                        allocation: info.AllocationBase as usize,
                        file,
                        size: (info.RegionSize / MIB).min(TOTAL),
                    });
                }
            }
            None
        }

        fn same(&self, process: HANDLE) -> bool {
            region(self.base).is_some_and(|info| {
                eligible(&info) && info.AllocationBase as usize == self.allocation
                    && info.BaseAddress as usize == self.base && info.RegionSize / MIB >= self.size
            }) && cache_file(process, self.base).as_ref() == Some(&self.file)
        }

        fn progress(&self, process: HANDLE, window: &mut Window) -> bool {
            let start = window.head.saturating_sub(8);
            let n = SAMPLES.min(self.size - start);
            let mut pages = [PSAPI_WORKING_SET_EX_INFORMATION::default(); SAMPLES];
            for (i, page) in pages[..n].iter_mut().enumerate() {
                page.VirtualAddress = (self.base + (start + i) * MIB) as *mut _;
            }
            // SAFETY: only asks the OS for metadata on this process's
            // addresses. The sized query buffer is local to this thread.
            if unsafe { K32QueryWorkingSetEx(process, pages.as_mut_ptr().cast(), size_of_val(&pages[..n]) as u32) } == 0 {
                return false;
            }
            window.observe(start, pages[..n].iter().map(|page| {
                // SAFETY: the query filled in the flags. Bit zero is Valid.
                unsafe { page.VirtualAttributes.Flags & 1 != 0 }
            }));
            true
        }
    }

    fn pressure(available: Option<u64>, floor_ok: bool) -> bool {
        !floor_ok || available.is_none_or(|bytes| bytes < 4 << 30)
    }

    pub(super) fn run(stop: &AtomicBool, wide: bool) {
        // SAFETY: this process's pseudo-handle, never a caller-supplied PID.
        let process = unsafe { GetCurrentProcess() };
        let began = Instant::now();
        let mut window = Window::default();
        let mut last = began;
        let mut io = Duration::ZERO;
        let mut samples = 0u32;
        let mut hints = 0u32;
        let mut queries = Duration::ZERO;
        let mut validation = Duration::ZERO;
        let mut first_ms = None;
        let mut mapping = None;
        let reason = loop {
            if stop.load(Ordering::Relaxed) {
                break "device returned";
            }
            if began.elapsed().as_secs() >= 50 || last.elapsed().as_secs() >= 2 {
                break "timeout";
            }
            if pressure(crate::host::available_physical_ram(), crate::host::host_ram_ok()) {
                break "RAM floor";
            }
            let Some(map) = mapping.as_ref() else {
                mapping = Map::find(process, stop);
                if mapping.is_none() {
                    std::thread::sleep(Duration::from_millis(40));
                }
                continue;
            };
            let before = window.head;
            let started = Instant::now();
            let ok = map.progress(process, &mut window);
            queries += started.elapsed();
            samples += 1;
            if !ok {
                break "working set unavailable";
            }
            if window.head != before {
                last = Instant::now();
            }
            if window.issued.max(window.head) >= map.size {
                break "view covered";
            }
            let Some((at, len)) = window.next(map.size, wide) else {
                std::thread::sleep(Duration::from_millis(4));
                continue;
            };
            // Revalidate the complete view before every hint. Never read
            // through a driver-owned pointer or change its page protections.
            let started = Instant::now();
            let same = map.same(process);
            validation += started.elapsed();
            if !same {
                break "mapping changed";
            }
            if wide {
                // Recheck after a potentially slow metadata query. Budget
                // even the entire outstanding hint against the 4 GiB floor.
                let left = crate::host::available_physical_ram()
                    .map(|bytes| bytes.saturating_sub((len * MIB) as u64));
                if pressure(left, crate::host::host_ram_ok()) {
                    break "RAM floor";
                }
                if began.elapsed().as_secs() >= 50 || last.elapsed().as_secs() >= 2 {
                    break "timeout";
                }
            }
            let range = WIN32_MEMORY_RANGE_ENTRY {
                VirtualAddress: (map.base + at * MIB) as *mut _,
                NumberOfBytes: len * MIB,
            };
            if stop.load(Ordering::Relaxed) {
                break "device returned";
            }
            first_ms.get_or_insert(began.elapsed().as_millis() as u64);
            let started = Instant::now();
            // SAFETY: the descriptor is live for this synchronous call.
            // Only the kernel handles the addresses. Unmapping races can
            // cause the hint to fail and cannot invalidate a Rust reference.
            if unsafe { PrefetchVirtualMemory(process, 1, &range, 0) } == 0 {
                break "hint failed";
            }
            io += started.elapsed();
            hints += 1;
            window.issued = at + len;
            window.total += len;
        };
        tracing::info!(
            reason,
            mapped_mb = mapping.as_ref().map_or(0, |m| m.size),
            observed_mb = window.head,
            requested_mb = window.total,
            ?first_ms,
            wide, samples, hints,
            working_set_ms = queries.as_millis() as u64,
            revalidate_ms = validation.as_millis() as u64,
            hint_ms = io.as_millis() as u64,
            elapsed_ms = began.elapsed().as_millis() as u64,
            "driver cache: device creation read-ahead"
        );
    }
}
