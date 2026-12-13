//! A store's data file mapped read-only, so a hit is one copy in user mode
//! from the system's file cache: no read call per request (and its trip
//! through the file system and its filters), and for a destination in
//! title memory no copy through a buffer of ours first.
//!
//! The view is the file as it was when the store opened; entries appended
//! later lie past it and are read as before. A page of the view that cannot
//! be brought in (a disk error) fails the copy instead of faulting the
//! process: the copy and the probe are routines of their own, and a
//! vectored handler sends a thread that faults inside the view at their one
//! access instruction to their failure return. A fault on the other side
//! (a guarded destination in title memory) is left to the handlers that
//! own it, and the copy goes on where it stopped.
//!
//! `LARP_DSTORAGE_MAPPED=0` reads hits with the read calls, as before.

use std::sync::OnceLock;

/// The mapped file: its address and the bytes mapped.
pub(crate) struct View {
    base: usize,
    len: u64,
}

// SAFETY: a read-only view of a file, mapped for the process's life.
unsafe impl Send for View {}
unsafe impl Sync for View {}

/// Whether store hits are copied from a mapped view.
pub(crate) fn enabled() -> bool {
    std::env::var_os("LARP_DSTORAGE_MAPPED").is_some_and(|value| value == "1")
}

/// Requests of at least this many bytes ask the system to bring their range
/// in before the copy: one read of the range where its pages are not in
/// memory, not one per fault cluster.
const PREFETCH_MIN: usize = 64 << 10;

impl View {
    /// Maps `path` whole, read-only; `None` (said) if the system refuses.
    pub(crate) fn map(path: &std::path::Path) -> Option<View> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileSizeEx, OPEN_EXISTING,
        };
        use windows_sys::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READONLY};
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: a NUL-terminated path; the handles are ours and closed here (the view keeps the mapping).
        unsafe {
            let file = CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            );
            if file == INVALID_HANDLE_VALUE {
                tracing::warn!(error = %std::io::Error::last_os_error(), "dstorage: the store's data file did not open to map");
                return None;
            }
            let mut size = 0i64;
            if GetFileSizeEx(file, &mut size) == 0 || size <= 0 {
                CloseHandle(file);
                return None;
            }
            let mapping = CreateFileMappingW(file, std::ptr::null(), PAGE_READONLY, 0, 0, std::ptr::null());
            CloseHandle(file);
            if mapping.is_null() {
                tracing::warn!(error = %std::io::Error::last_os_error(), "dstorage: the store's data file did not map");
                return None;
            }
            let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
            CloseHandle(mapping);
            if view.Value.is_null() {
                tracing::warn!(error = %std::io::Error::last_os_error(), "dstorage: the store's data file's view did not map");
                return None;
            }
            let view = View { base: view.Value as usize, len: size as u64 };
            let _ = FAULTS_IN.set((view.base, size as usize));
            install();
            Some(view)
        }
    }

    /// The view's bytes at `[offset, offset + len)`, if it maps them.
    pub(crate) fn at(&self, offset: u64, len: usize) -> Option<*const u8> {
        (offset.checked_add(len as u64)? <= self.len).then(|| (self.base + offset as usize) as *const u8)
    }
}

/// The view a fault is checked against ([`View::map`] sets it once).
static FAULTS_IN: OnceLock<(usize, usize)> = OnceLock::new();

/// Asks the system to bring `[src, src + len)` of the view into memory, at once, where it is not.
pub(crate) fn prefetch(src: *const u8, len: usize) {
    use windows_sys::Win32::System::Memory::{PrefetchVirtualMemory, WIN32_MEMORY_RANGE_ENTRY};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if len < PREFETCH_MIN {
        return;
    }
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| !std::env::var_os("LARP_DSTORAGE_PREFETCH_INLINE").is_some_and(|v| v == "0")) {
        return;
    }
    let _zone = larp_tracy::zone!("dstorage: hint one decoded cache range");
    let range = WIN32_MEMORY_RANGE_ENTRY { VirtualAddress: src.cast_mut().cast(), NumberOfBytes: len };
    // SAFETY: a range of our own view; the call only reads it in.
    unsafe { PrefetchVirtualMemory(GetCurrentProcess(), 1, &range, 0) };
}

/// Asks the system to bring the view's `ranges` (address, length) into
/// memory, at once, where they are not: one call for them all, joined
/// where they touch.
pub(crate) fn prefetch_ranges(ranges: &mut [(usize, usize)]) {
    use windows_sys::Win32::System::Memory::{PrefetchVirtualMemory, WIN32_MEMORY_RANGE_ENTRY};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if ranges.is_empty() {
        return;
    }
    static MERGE_GAPS: OnceLock<bool> = OnceLock::new();
    let merge_gaps = *MERGE_GAPS.get_or_init(|| std::env::var_os("LARP_DSTORAGE_PREFETCH_MERGE_GAPS").is_some_and(|v| v == "1"));
    ranges.sort_unstable();
    let mut entries: Vec<WIN32_MEMORY_RANGE_ENTRY> = Vec::with_capacity(ranges.len());
    let mut extra = 0;
    for &(at, len) in ranges.iter() {
        if let Some(last) = entries.last_mut() {
            let first = last.VirtualAddress as usize;
            let gap = at.saturating_sub(first + last.NumberOfBytes);
            let joined = last.NumberOfBytes.max(at + len - first);
            // Bound both the extent and the read amplification of joining
            // nearby records. Overlapping ranges always coalesce.
            if gap == 0 || (merge_gaps && gap <= 64 << 10 && joined <= 1 << 20 && extra + gap <= joined / 5) {
                last.NumberOfBytes = joined;
                extra += gap;
                continue;
            }
        }
        entries.push(WIN32_MEMORY_RANGE_ENTRY { VirtualAddress: at as *mut _, NumberOfBytes: len });
        extra = 0;
    }
    let zone = larp_tracy::zone!("dstorage: hint decoded cache pages");
    if zone.on() {
        let bytes: usize = entries.iter().map(|entry| entry.NumberOfBytes).sum();
        zone.text(format_args!("ranges={} bytes={bytes}", entries.len()));
    }
    for chunk in entries.chunks(1024) {
        // SAFETY: ranges of our own view; the call only reads them in.
        unsafe { PrefetchVirtualMemory(GetCurrentProcess(), chunk.len(), chunk.as_ptr(), 0) };
    }
}

/// Touches every page of `[src, src + len)` of the view, so that the copy
/// after it waits for no disk; false if a page could not be brought in.
pub(crate) fn touch(src: *const u8, len: usize) -> bool {
    if len == 0 {
        return true;
    }
    let first = (src as usize) & !4095;
    let _zone = larp_tracy::zone!("dstorage: touch decoded cache pages");
    // SAFETY: the routine reads one byte per page of the range, which the
    // view maps; a fault inside the view goes to its failure return.
    unsafe { larp_dstorage_view_touch(first, src as usize + len) == 0 }
}

/// Copies `src` (in the view) into `dst`; false if a page of the view could
/// not be brought in (`dst` then holds part of the bytes).
pub(crate) fn copy(dst: &mut [u8], src: *const u8) -> bool {
    if dst.is_empty() {
        return true;
    }
    let _zone = larp_tracy::zone!("dstorage: copy mapped decoded payload");
    // SAFETY: `src` holds `dst.len()` bytes of the view; `dst` is writable.
    // A fault inside the view goes to the routine's failure return; one in
    // `dst` (a guarded title page) is its handlers', and the copy goes on.
    unsafe { larp_dstorage_view_copy(dst.as_mut_ptr(), src, dst.len()) == 0 }
}

#[cfg(target_arch = "x86_64")]
std::arch::global_asm!(
    ".section .text,\"xr\"",
    ".p2align 4",
    ".globl larp_dstorage_view_copy",
    ".def larp_dstorage_view_copy; .scl 2; .type 32; .endef",
    ".seh_proc larp_dstorage_view_copy",
    "larp_dstorage_view_copy:",
    "push rdi",
    ".seh_pushreg rdi",
    "push rsi",
    ".seh_pushreg rsi",
    ".seh_endprologue",
    "mov rdi, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    ".globl larp_dstorage_view_copy_at",
    "larp_dstorage_view_copy_at:",
    "rep movsb",
    "xor eax, eax",
    "pop rsi",
    "pop rdi",
    "ret",
    ".globl larp_dstorage_view_copy_fault",
    "larp_dstorage_view_copy_fault:",
    "mov eax, 1",
    "pop rsi",
    "pop rdi",
    "ret",
    ".seh_endproc",
    ".p2align 4",
    ".globl larp_dstorage_view_touch",
    ".def larp_dstorage_view_touch; .scl 2; .type 32; .endef",
    "larp_dstorage_view_touch:",
    "2:",
    "cmp rcx, rdx",
    "jae 3f",
    ".globl larp_dstorage_view_touch_at",
    "larp_dstorage_view_touch_at:",
    "movzx eax, byte ptr [rcx]",
    "add rcx, 4096",
    "jmp 2b",
    "3:",
    "xor eax, eax",
    "ret",
    ".globl larp_dstorage_view_touch_fault",
    "larp_dstorage_view_touch_fault:",
    "mov eax, 1",
    "ret",
);

#[cfg(target_arch = "x86_64")]
unsafe extern "C" {
    fn larp_dstorage_view_copy(dst: *mut u8, src: *const u8, len: usize) -> u32;
    fn larp_dstorage_view_touch(from: usize, end: usize) -> u32;
    static larp_dstorage_view_copy_at: u8;
    static larp_dstorage_view_copy_fault: u8;
    static larp_dstorage_view_touch_at: u8;
    static larp_dstorage_view_touch_fault: u8;
}

/// The handler for faults inside the view at the copy's and the probe's
/// access instructions.
fn install() {
    use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_IN_PAGE_ERROR, NTSTATUS};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    };
    unsafe extern "system" fn on_fault(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes the exception being dispatched and the
        // faulting thread's context.
        unsafe {
            let r = &*(*info).ExceptionRecord;
            let code = r.ExceptionCode;
            if code != EXCEPTION_ACCESS_VIOLATION as NTSTATUS && code != EXCEPTION_IN_PAGE_ERROR as NTSTATUS {
                return EXCEPTION_CONTINUE_SEARCH;
            }
            let Some(&(base, len)) = FAULTS_IN.get() else { return EXCEPTION_CONTINUE_SEARCH };
            let at = if r.NumberParameters >= 2 { r.ExceptionInformation[1] } else { return EXCEPTION_CONTINUE_SEARCH };
            if at < base || at - base >= len {
                return EXCEPTION_CONTINUE_SEARCH;
            }
            let context = &mut *(*info).ContextRecord;
            let rip = context.Rip as usize;
            if rip == std::ptr::addr_of!(larp_dstorage_view_copy_at) as usize {
                context.Rip = std::ptr::addr_of!(larp_dstorage_view_copy_fault) as u64;
                return EXCEPTION_CONTINUE_EXECUTION;
            }
            if rip == std::ptr::addr_of!(larp_dstorage_view_touch_at) as usize {
                context.Rip = std::ptr::addr_of!(larp_dstorage_view_touch_fault) as u64;
                return EXCEPTION_CONTINUE_EXECUTION;
            }
            EXCEPTION_CONTINUE_SEARCH
        }
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: the handler moves only a thread that faulted inside the view
    // at one of our two access instructions, to that routine's failure return.
    ONCE.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(on_fault));
    });
}
