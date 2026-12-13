//! Keep the game image and the runtime executable resident during gameplay.

use std::{ffi::c_void, sync::OnceLock};

use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleExW;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_IMAGE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_GUARD, PAGE_NOACCESS,
    VirtualLock, VirtualQuery, VirtualUnlock,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessWorkingSetSize, SetProcessWorkingSetSize,
};

const MAX_IMAGE_BYTES: usize = 256 << 20;
const MIN_AVAILABLE_BYTES: u64 = 2 << 30;
const QUOTA_HEADROOM: usize = 8 << 20;

type Region = (usize, usize);

pub(super) struct ImageResidency(Vec<Region>);

impl ImageResidency {
    pub(super) fn lock(title_base: usize) -> Option<Self> {
        if !std::env::var_os("LARP_LOCK_EXECUTABLE_IMAGES").is_none_or(|mode| mode == "1") {
            return None;
        }

        let _zone = larp_tracy::zone!("image residency: lock executable mappings");
        // SAFETY: a null module name requests this process's own executable.
        let runtime_base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        let mut regions = image_regions(title_base)?;
        let title_bytes: usize = regions.iter().map(|region| region.1).sum();
        if runtime_base != title_base {
            regions.extend(image_regions(runtime_base)?);
        }
        Self::lock_regions("game and runtime images", regions, title_bytes)
    }

    fn lock_regions(label: &str, regions: Vec<Region>, title_bytes: usize) -> Option<Self> {
        if regions.is_empty() {
            return None;
        }
        let bytes: usize = regions.iter().map(|region| region.1).sum();
        let mut memory = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: memory is a writable MEMORYSTATUSEX with its size set.
        if bytes > MAX_IMAGE_BYTES
            || unsafe { GlobalMemoryStatusEx(&mut memory) } == 0
            || memory.ullAvailPhys < MIN_AVAILABLE_BYTES + bytes as u64
        {
            tracing::info!(
                bytes,
                available = memory.ullAvailPhys,
                "image residency: skipped due to memory limits"
            );
            return None;
        }

        let (mut minimum, mut maximum) = (0, 0);
        // SAFETY: these calls use the current process and writable size outputs.
        let process = unsafe { GetCurrentProcess() };
        if unsafe { GetProcessWorkingSetSize(process, &mut minimum, &mut maximum) } == 0 {
            tracing::warn!(error = %std::io::Error::last_os_error(), "image residency: could not read working-set quota");
            return None;
        }
        let needed = minimum.saturating_add(bytes).saturating_add(QUOTA_HEADROOM);
        // SAFETY: the handle names the current process and both sizes are finite.
        if unsafe { SetProcessWorkingSetSize(process, needed, maximum.max(needed)) } == 0 {
            tracing::warn!(error = %std::io::Error::last_os_error(), bytes, "image residency: could not raise working-set quota");
            return None;
        }

        let mut residency = Self(Vec::with_capacity(regions.len()));
        for (region, length) in regions {
            // SAFETY: VirtualQuery reported a committed, readable MEM_IMAGE
            // range. Both modules stay mapped until this guard is dropped.
            if unsafe { VirtualLock(region as *const c_void, length) } == 0 {
                tracing::warn!(error = %std::io::Error::last_os_error(), length, "image residency: could not lock image region");
                continue;
            }
            residency.0.push((region, length));
        }
        let locked: usize = residency.0.iter().map(|region| region.1).sum();
        tracing::info!(
            locked,
            bytes,
            title_bytes,
            label,
            "image residency: executable mappings locked"
        );
        Some(residency)
    }
}

impl Drop for ImageResidency {
    fn drop(&mut self) {
        for &(region, length) in &self.0 {
            // SAFETY: these are the ranges successfully locked by this guard.
            unsafe { VirtualUnlock(region as *const c_void, length) };
        }
    }
}

fn image_regions(base: usize) -> Option<Vec<Region>> {
    if base == 0 {
        return None;
    }
    let mut regions = Vec::new();
    let mut address = base;
    loop {
        // SAFETY: mbi is writable for the supplied length. VirtualQuery only
        // queries metadata for address and does not read the target memory.
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let found = unsafe {
            VirtualQuery(
                address as *const c_void,
                &mut mbi,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if found == 0 || mbi.AllocationBase as usize != base || mbi.Type != MEM_IMAGE {
            break;
        }
        address = (mbi.BaseAddress as usize).checked_add(mbi.RegionSize)?;
        if address.checked_sub(base)? > MAX_IMAGE_BYTES {
            return None;
        }
        if mbi.State == MEM_COMMIT
            && mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0
            && mbi.Protect & 0xff != PAGE_EXECUTE
        {
            regions.push((mbi.BaseAddress as usize, mbi.RegionSize));
        }
    }
    Some(regions)
}

/// Called once the device and its pipeline warmup have loaded D3D12Core.
pub(super) fn lock_d3d12_core() {
    static CORE: OnceLock<Option<(usize, ImageResidency)>> = OnceLock::new();
    CORE.get_or_init(|| {
        let _zone = larp_tracy::zone!("image residency: lock D3D12Core");
        let name: Vec<_> = "D3D12Core.dll".encode_utf16().chain([0]).collect();
        let mut module = std::ptr::null_mut();
        // SAFETY: name is terminated and module is writable. A successful
        // call acquires a module reference for the process lifetime.
        if unsafe { GetModuleHandleExW(0, name.as_ptr(), &mut module) } == 0 {
            tracing::info!("image residency: D3D12Core is not loaded");
            return None;
        }
        let residency = image_regions(module as usize)
            .and_then(|regions| ImageResidency::lock_regions("D3D12Core.dll", regions, 0));
        if let Some(residency) = residency {
            return Some((module as usize, residency));
        }
        // SAFETY: release the reference acquired above when there are no locks.
        unsafe { FreeLibrary(module) };
        None
    });
}
