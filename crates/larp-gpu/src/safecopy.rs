//! Reads of title memory in place, without a call into the system (x86_64
//! builds), where we know the pages are readable before touching them.
//!
//! A refresh reads title memory through the kernel
//! (`crate::host::copy_mapped`, `ReadProcessMemory` of our own process) so
//! that a page that is not there (the runtime remapping it, a streamed
//! texture's missing mips) makes the read fail instead of faulting. That is
//! a system call per range: 19,592 a frame in the refresh phase of one run,
//! 75.9 ms with their bytes, and under Wine each one also takes the lock
//! over the process's memory map.
//!
//! Here the bytes are copied by one `rep movsb`, only where the source is
//! known readable from our own notes, decided before the copy
//! (`crate::watch::read_only_why`): every 64 KiB block of the range is
//! view memory we made read-only ourselves and the runtime has not remapped
//! since, and the copy runs while the runtime cannot remap it
//! (`crate::watch::title_memory_reading_now`). Only into memory of ours
//! (`crate::host::read_to`). Anything else (write-watched heaps, whose
//! protection is the title's; blocks open for writing; memory that is no
//! title memory, such as the thread stack beside title memory that one run
//! read through its guard page) goes through the kernel, as before.
//!
//! Two kinds of memory are read in place with the guards not asked:
//! - a range that lies whole in one of the title's heaps committed at their
//!   reservation, the write-combined heap and the coherent heaps
//!   (`crate::regions::in_committed_heap`), with nothing asked at all: the
//!   title makes each with one call that reserves and commits it readable
//!   and writable, the runtime answers the call with plain committed memory
//!   and maps no view into it (`larp_hle`, `XMemVirtualAlloc`), the
//!   title has no call that changes a protection, and it frees them only as
//!   it ends. Buffer objects' and taken buffers' bytes are read from them
//!   at every close of a lock;
//! - a range that views the runtime mapped show whole
//!   (`crate::titleviews::shown`), asked while the mapping holds still, for
//!   every reader ([`read`] says why such a view is readable).
//!
//! A vectored handler stays as a backstop: an access violation or in-page
//! error at the routine's one copy instruction sends the thread to the
//! failure return, and the kernel then reads the range. The reads above
//! expect none; one reader relies on it ([`copy_known`] of memory that
//! may be gone). Guard pages and stack overflows are not taken.

#[cfg(target_arch = "x86_64")]
std::arch::global_asm!(
    ".section .text,\"xr\"",
    ".p2align 4",
    ".globl larp_read_in_place",
    ".def larp_read_in_place; .scl 2; .type 32; .endef",
    ".seh_proc larp_read_in_place",
    "larp_read_in_place:",
    "push rdi",
    ".seh_pushreg rdi",
    "push rsi",
    ".seh_pushreg rsi",
    ".seh_endprologue",
    "mov rdi, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    ".globl larp_read_in_place_at",
    "larp_read_in_place_at:",
    "rep movsb",
    "xor eax, eax",
    "pop rsi",
    "pop rdi",
    "ret",
    ".globl larp_read_in_place_fault",
    "larp_read_in_place_fault:",
    "mov eax, 1",
    "pop rsi",
    "pop rdi",
    "ret",
    ".seh_endproc",
);

// R-422 Zen 5 AVX-512F fault-tolerant unfenced WC streaming copy for `len >= 64`
// (Windows x64 ABI: `rcx=dst, rdx=src, r8=len`).
#[cfg(target_arch = "x86_64")]
std::arch::global_asm!(
    ".section .text,\"xr\"",
    ".p2align 4",
    ".globl larp_read_in_place_avx512_wc_unfenced",
    ".def larp_read_in_place_avx512_wc_unfenced; .scl 2; .type 32; .endef",
    ".seh_proc larp_read_in_place_avx512_wc_unfenced",
    "larp_read_in_place_avx512_wc_unfenced:",
    ".seh_endprologue",
    "lea r9, [rdx + r8]",
    "lea r10, [rcx + r8]",
    ".globl larp_read_in_place_avx512_wc_begin",
    "larp_read_in_place_avx512_wc_begin:",
    "cmp r8, 128",
    "jb 60f",
    "cmp r8, 256",
    "jb 61f",
    "test rcx, 63",
    "jz 62f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "mov rax, rcx",
    "and rax, 63",
    "mov r11d, 64",
    "sub r11, rax",
    "add rcx, r11",
    "add rdx, r11",
    "sub r8, r11",
    "62:",
    "cmp r8, 512",
    "jb 65f",
    ".p2align 4",
    "63:",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovdqu64 zmm18, zmmword ptr [rdx + 128]",
    "vmovdqu64 zmm19, zmmword ptr [rdx + 192]",
    "vmovdqu64 zmm20, zmmword ptr [rdx + 256]",
    "vmovdqu64 zmm21, zmmword ptr [rdx + 320]",
    "vmovdqu64 zmm22, zmmword ptr [rdx + 384]",
    "vmovdqu64 zmm23, zmmword ptr [rdx + 448]",
    "vmovntdq zmmword ptr [rcx], zmm16",
    "vmovntdq zmmword ptr [rcx + 64], zmm17",
    "vmovntdq zmmword ptr [rcx + 128], zmm18",
    "vmovntdq zmmword ptr [rcx + 192], zmm19",
    "vmovntdq zmmword ptr [rcx + 256], zmm20",
    "vmovntdq zmmword ptr [rcx + 320], zmm21",
    "vmovntdq zmmword ptr [rcx + 384], zmm22",
    "vmovntdq zmmword ptr [rcx + 448], zmm23",
    "add rdx, 512",
    "add rcx, 512",
    "sub r8, 512",
    "cmp r8, 512",
    "jae 63b",
    "65:",
    "test r8, 256",
    "jz 66f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovdqu64 zmm18, zmmword ptr [rdx + 128]",
    "vmovdqu64 zmm19, zmmword ptr [rdx + 192]",
    "vmovntdq zmmword ptr [rcx], zmm16",
    "vmovntdq zmmword ptr [rcx + 64], zmm17",
    "vmovntdq zmmword ptr [rcx + 128], zmm18",
    "vmovntdq zmmword ptr [rcx + 192], zmm19",
    "add rdx, 256",
    "add rcx, 256",
    "66:",
    "test r8, 128",
    "jz 67f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovntdq zmmword ptr [rcx], zmm16",
    "vmovntdq zmmword ptr [rcx + 64], zmm17",
    "add rdx, 128",
    "add rcx, 128",
    "67:",
    "test r8, 64",
    "jz 68f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovntdq zmmword ptr [rcx], zmm16",
    "68:",
    "test r8, 63",
    "jz 69f",
    "vmovdqu64 zmm16, zmmword ptr [r9 - 64]",
    "vmovdqu64 zmmword ptr [r10 - 64], zmm16",
    "jmp 69f",
    "60:",
    "cmp r8, 64",
    "je 601f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [r9 - 64]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "vmovdqu64 zmmword ptr [r10 - 64], zmm17",
    "jmp 69f",
    "601:",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "jmp 69f",
    "61:",
    "cmp r8, 128",
    "je 611f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovdqu64 zmm18, zmmword ptr [r9 - 128]",
    "vmovdqu64 zmm19, zmmword ptr [r9 - 64]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "vmovdqu64 zmmword ptr [rcx + 64], zmm17",
    "vmovdqu64 zmmword ptr [r10 - 128], zmm18",
    "vmovdqu64 zmmword ptr [r10 - 64], zmm19",
    "jmp 69f",
    "611:",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "vmovdqu64 zmmword ptr [rcx + 64], zmm17",
    ".globl larp_read_in_place_avx512_wc_end",
    "larp_read_in_place_avx512_wc_end:",
    "69:",
    "xor eax, eax",
    "ret",
    ".globl larp_read_in_place_avx512_wc_fault",
    "larp_read_in_place_avx512_wc_fault:",
    "mov eax, 1",
    "ret",
    ".seh_endproc",
);

// Zen 5 AVX-512F fault-tolerant TEMPORAL copy (`vmovdqu64`, zero
// `vmovntdq`, zero `_mm_sfence()`) for WB CPU destinations (`safecopy::read` /
// `safecopy::copy_known`, `len >= 64`). Uses volatile `zmm16..zmm23` only.
#[cfg(target_arch = "x86_64")]
std::arch::global_asm!(
    ".section .text,\"xr\"",
    ".p2align 4",
    ".globl larp_read_in_place_avx512_wb",
    ".def larp_read_in_place_avx512_wb; .scl 2; .type 32; .endef",
    ".seh_proc larp_read_in_place_avx512_wb",
    "larp_read_in_place_avx512_wb:",
    ".seh_endprologue",
    "lea r9, [rdx + r8]",
    "lea r10, [rcx + r8]",
    ".globl larp_read_in_place_avx512_wb_begin",
    "larp_read_in_place_avx512_wb_begin:",
    "cmp r8, 128",
    "jb 80f",
    "cmp r8, 256",
    "jb 81f",
    "cmp r8, 512",
    "jb 85f",
    ".p2align 4",
    "83:",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovdqu64 zmm18, zmmword ptr [rdx + 128]",
    "vmovdqu64 zmm19, zmmword ptr [rdx + 192]",
    "vmovdqu64 zmm20, zmmword ptr [rdx + 256]",
    "vmovdqu64 zmm21, zmmword ptr [rdx + 320]",
    "vmovdqu64 zmm22, zmmword ptr [rdx + 384]",
    "vmovdqu64 zmm23, zmmword ptr [rdx + 448]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "vmovdqu64 zmmword ptr [rcx + 64], zmm17",
    "vmovdqu64 zmmword ptr [rcx + 128], zmm18",
    "vmovdqu64 zmmword ptr [rcx + 192], zmm19",
    "vmovdqu64 zmmword ptr [rcx + 256], zmm20",
    "vmovdqu64 zmmword ptr [rcx + 320], zmm21",
    "vmovdqu64 zmmword ptr [rcx + 384], zmm22",
    "vmovdqu64 zmmword ptr [rcx + 448], zmm23",
    "add rdx, 512",
    "add rcx, 512",
    "sub r8, 512",
    "cmp r8, 512",
    "jae 83b",
    "85:",
    "test r8, 256",
    "jz 86f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovdqu64 zmm18, zmmword ptr [rdx + 128]",
    "vmovdqu64 zmm19, zmmword ptr [rdx + 192]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "vmovdqu64 zmmword ptr [rcx + 64], zmm17",
    "vmovdqu64 zmmword ptr [rcx + 128], zmm18",
    "vmovdqu64 zmmword ptr [rcx + 192], zmm19",
    "add rdx, 256",
    "add rcx, 256",
    "86:",
    "test r8, 128",
    "jz 87f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "vmovdqu64 zmmword ptr [rcx + 64], zmm17",
    "add rdx, 128",
    "add rcx, 128",
    "87:",
    "test r8, 64",
    "jz 88f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "88:",
    "test r8, 63",
    "jz 89f",
    "vmovdqu64 zmm16, zmmword ptr [r9 - 64]",
    "vmovdqu64 zmmword ptr [r10 - 64], zmm16",
    "jmp 89f",
    "80:",
    "cmp r8, 64",
    "je 801f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [r9 - 64]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "vmovdqu64 zmmword ptr [r10 - 64], zmm17",
    "jmp 89f",
    "801:",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "jmp 89f",
    "81:",
    "cmp r8, 128",
    "je 811f",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovdqu64 zmm18, zmmword ptr [r9 - 128]",
    "vmovdqu64 zmm19, zmmword ptr [r9 - 64]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "vmovdqu64 zmmword ptr [rcx + 64], zmm17",
    "vmovdqu64 zmmword ptr [r10 - 128], zmm18",
    "vmovdqu64 zmmword ptr [r10 - 64], zmm19",
    "jmp 89f",
    "811:",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "vmovdqu64 zmmword ptr [rcx + 64], zmm17",
    ".globl larp_read_in_place_avx512_wb_end",
    "larp_read_in_place_avx512_wb_end:",
    "89:",
    "xor eax, eax",
    "ret",
    ".globl larp_read_in_place_avx512_wb_fault",
    "larp_read_in_place_avx512_wb_fault:",
    "mov eax, 1",
    "ret",
    ".seh_endproc",
);

// R-422 Zen 5 AVX-512F fault-tolerant single-pass WB-only 256 B-granule
// compare-and-copy (Windows x64 ABI: `rcx=dst (WB!), rdx=src (title),
// r8=granules (<= 256), r9=dirty_mask (*mut u64, 4 u64s)`).
// NEVER call with WC `dst` (caller enforces `!shadow.mapped`).
#[cfg(target_arch = "x86_64")]
std::arch::global_asm!(
    ".section .text,\"xr\"",
    ".p2align 4",
    ".globl larp_diff_copy_wb_avx512",
    ".def larp_diff_copy_wb_avx512; .scl 2; .type 32; .endef",
    ".seh_proc larp_diff_copy_wb_avx512",
    "larp_diff_copy_wb_avx512:",
    ".seh_endprologue",
    "test r8, r8",
    "jz 79f",
    "xor r10d, r10d",
    ".globl larp_diff_copy_wb_avx512_begin",
    "larp_diff_copy_wb_avx512_begin:",
    ".p2align 4",
    "70:",
    "vmovdqu64 zmm16, zmmword ptr [rdx]",
    "vmovdqu64 zmm17, zmmword ptr [rdx + 64]",
    "vmovdqu64 zmm18, zmmword ptr [rdx + 128]",
    "vmovdqu64 zmm19, zmmword ptr [rdx + 192]",
    "vmovdqu64 zmm20, zmmword ptr [rcx]",
    "vmovdqu64 zmm21, zmmword ptr [rcx + 64]",
    "vmovdqu64 zmm22, zmmword ptr [rcx + 128]",
    "vmovdqu64 zmm23, zmmword ptr [rcx + 192]",
    "vpxorq zmm20, zmm20, zmm16",
    "vpxorq zmm21, zmm21, zmm17",
    "vpxorq zmm22, zmm22, zmm18",
    "vpxorq zmm23, zmm23, zmm19",
    "vporq zmm20, zmm20, zmm21",
    "vporq zmm22, zmm22, zmm23",
    "vporq zmm20, zmm20, zmm22",
    "vptestmq k1, zmm20, zmm20",
    "kmovw eax, k1",
    "test eax, eax",
    "jz 71f",
    "vmovdqu64 zmmword ptr [rcx], zmm16",
    "vmovdqu64 zmmword ptr [rcx + 64], zmm17",
    "vmovdqu64 zmmword ptr [rcx + 128], zmm18",
    "vmovdqu64 zmmword ptr [rcx + 192], zmm19",
    "bts qword ptr [r9], r10",
    "71:",
    "add rdx, 256",
    "add rcx, 256",
    "inc r10",
    "cmp r10, r8",
    "jb 70b",
    ".globl larp_diff_copy_wb_avx512_end",
    "larp_diff_copy_wb_avx512_end:",
    "79:",
    "xor eax, eax",
    "ret",
    ".globl larp_diff_copy_wb_avx512_fault",
    "larp_diff_copy_wb_avx512_fault:",
    "mov eax, 1",
    "ret",
    ".seh_endproc",
);

#[cfg(target_arch = "x86_64")]
unsafe extern "C" {
    /// Copies `len` bytes from `src` to `dst`; 0 if done, 1 if a page
    /// faulted (part of `dst` may be written).
    fn larp_read_in_place(dst: *mut u8, src: *const u8, len: usize) -> u32;
    fn larp_read_in_place_avx512_wc_unfenced(dst: *mut u8, src: *const u8, len: usize) -> u32;
    fn larp_read_in_place_avx512_wb(dst: *mut u8, src: *const u8, len: usize) -> u32;
    fn larp_diff_copy_wb_avx512(dst: *mut u8, src: *const u8, granules: usize, dirty_mask: *mut u64) -> u32;
    /// The copy instruction / faultable ranges, and where a fault goes on.
    static larp_read_in_place_at: u8;
    static larp_read_in_place_fault: u8;
    static larp_read_in_place_avx512_wc_begin: u8;
    static larp_read_in_place_avx512_wc_end: u8;
    static larp_read_in_place_avx512_wc_fault: u8;
    static larp_read_in_place_avx512_wb_begin: u8;
    static larp_read_in_place_avx512_wb_end: u8;
    static larp_read_in_place_avx512_wb_fault: u8;
    static larp_diff_copy_wb_avx512_begin: u8;
    static larp_diff_copy_wb_avx512_end: u8;
    static larp_diff_copy_wb_avx512_fault: u8;
}

#[cfg(target_arch = "x86_64")]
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
            let context = &mut *(*info).ContextRecord;
            let rip = context.Rip as usize;
            if rip == std::ptr::addr_of!(larp_read_in_place_at) as usize {
                // Not expected (the source is known readable, the destination
                // is ours): the kernel reads the range, as it would have.
                context.Rip = std::ptr::addr_of!(larp_read_in_place_fault) as u64;
                return EXCEPTION_CONTINUE_EXECUTION;
            }
            if rip >= std::ptr::addr_of!(larp_read_in_place_avx512_wc_begin) as usize
                && rip < std::ptr::addr_of!(larp_read_in_place_avx512_wc_end) as usize
            {
                context.Rip = std::ptr::addr_of!(larp_read_in_place_avx512_wc_fault) as u64;
                return EXCEPTION_CONTINUE_EXECUTION;
            }
            if rip >= std::ptr::addr_of!(larp_read_in_place_avx512_wb_begin) as usize
                && rip < std::ptr::addr_of!(larp_read_in_place_avx512_wb_end) as usize
            {
                context.Rip = std::ptr::addr_of!(larp_read_in_place_avx512_wb_fault) as u64;
                return EXCEPTION_CONTINUE_EXECUTION;
            }
            if rip >= std::ptr::addr_of!(larp_diff_copy_wb_avx512_begin) as usize
                && rip < std::ptr::addr_of!(larp_diff_copy_wb_avx512_end) as usize
            {
                context.Rip = std::ptr::addr_of!(larp_diff_copy_wb_avx512_fault) as u64;
                return EXCEPTION_CONTINUE_EXECUTION;
            }
            EXCEPTION_CONTINUE_SEARCH
        }
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: the handler reads the exception and moves only a thread that
    // faulted on our copy instruction to that routine's failure return.
    ONCE.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(on_fault));
    });
}

/// Since the last frame-rate line, reads of title memory that went through
/// the kernel, by why, as (reads, bytes): 0 into title memory (a title
/// buffer copy), 1 unused, 2 the runtime was changing the
/// range's mapping, 3 the guards' lock was held, 4 view memory the guards
/// know but do not hold read-only now, 5 memory the guards do not keep.
pub(crate) static NOT_IN_PLACE: [[std::sync::atomic::AtomicU64; 2]; 6] =
    [const { [const { std::sync::atomic::AtomicU64::new(0) }; 2] }; 6];

/// Counts a read the kernel does, `why` as in [`NOT_IN_PLACE`].
pub(crate) fn not_in_place(why: usize, len: usize) {
    NOT_IN_PLACE[why][0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    NOT_IN_PLACE[why][1].fetch_add(len as u64, std::sync::atomic::Ordering::Relaxed);
}

/// How a copy or fill step's first read of title memory went
/// ([`step`]); the index of a row of [`STEPS`].
pub(crate) mod how {
    /// In place: views the runtime mapped show every byte ([`super::read`]).
    pub(crate) const VIEWS: u8 = 0;
    /// In place by the guards' rule (blocks read-only by our hand).
    pub(crate) const GUARDS: u8 = 1;
    /// Done on the card (`host::copy_late`, `host::fill_late`): no
    /// read on the CPU.
    #[cfg(feature = "diagnostics")]
    pub(crate) const CARD: u8 = 2;
    /// Through the kernel: the destination is title memory (a title buffer
    /// copy on the CPU), which is only written through it.
    pub(crate) const TITLE_DST: u8 = 3;
    /// Through the kernel: views do not show every byte and the guards'
    /// rule says no.
    pub(crate) const NOT_SHOWN: u8 = 4;
    /// Through the kernel: the runtime was changing the range's mapping.
    pub(crate) const CHANGING: u8 = 5;
    /// Through the kernel: the copy in place faulted (expected never).
    pub(crate) const FAULTED: u8 = 6;
    /// In place: the source lies whole in a heap of the title's committed
    /// at its reservation, for the run ([`super::read`]).
    pub(crate) const HEAPS: u8 = 7;
    /// No read of title memory (nothing to copy, or a diagnostics copy
    /// mode).
    pub(crate) const NONE: u8 = 8;
    #[cfg(feature = "diagnostics")]
    pub(crate) const N: usize = 9;
}

/// Outside a step.
const NOT_STEP: u8 = u8::MAX;

thread_local! {
    /// In a copy or fill step: [`how::NONE`] until its first read says how
    /// it went; [`NOT_STEP`] outside one.
    static STEP: std::cell::Cell<u8> = const { std::cell::Cell::new(NOT_STEP) };
}

/// While it lives, reads of title memory on this thread are a copy or
/// fill step's ([`step`]).
pub(crate) struct Step(());

impl Step {
    /// How the step's first read went ([`how`]).
    #[cfg(feature = "diagnostics")]
    pub(crate) fn how(&self) -> u8 {
        STEP.with(|s| s.get())
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        STEP.with(|s| s.set(NOT_STEP));
    }
}

/// Reads of title memory on this thread are a copy or fill step's until
/// what it returns is dropped.
pub(crate) fn step() -> Step {
    STEP.with(|s| s.set(how::NONE));
    Step(())
}

/// Notes how a read went, if it is a step's first.
pub(crate) fn step_read(how: u8) {
    STEP.with(|s| {
        if s.get() == how::NONE {
            s.set(how);
        }
    });
}

/// Diagnostics: copy and fill steps since the last line, by producer
/// (`crate::host::StepFrom`) and [`how`] their first read went, as
/// (steps, bytes).
#[cfg(feature = "diagnostics")]
static STEPS: [[[std::sync::atomic::AtomicU64; 2]; how::N]; crate::host::StepFrom::N] =
    [const { [const { [const { std::sync::atomic::AtomicU64::new(0) }; 2] }; how::N] }; crate::host::StepFrom::N];

/// Diagnostics: counts a step of `from` of `len` bytes that went `how`.
#[cfg(feature = "diagnostics")]
pub(crate) fn count_step(from: crate::host::StepFrom, how: u8, len: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    let row = &STEPS[from as usize][usize::from(how).min(how::N - 1)];
    row[0].fetch_add(1, Relaxed);
    row[1].fetch_add(len as u64, Relaxed);
}

/// Diagnostics: the steps' lines, one per producer that made steps, per
/// frame.
#[cfg(feature = "diagnostics")]
pub(crate) fn steps_line(frames: f64) {
    use std::sync::atomic::Ordering::Relaxed;
    for from in crate::host::StepFrom::ALL {
        let r: Vec<[f64; 2]> = STEPS[from as usize]
            .iter()
            .map(|r| [r[0].swap(0, Relaxed) as f64 / frames, r[1].swap(0, Relaxed) as f64 / 1e6 / frames])
            .collect();
        let (steps, mb) = r.iter().fold((0.0, 0.0), |(n, b), r| (n + r[0], b + r[1]));
        if steps == 0.0 {
            continue;
        }
        let kernel: f64 = [how::TITLE_DST, how::NOT_SHOWN, how::CHANGING, how::FAULTED]
            .iter()
            .map(|&h| r[usize::from(h)][0])
            .sum();
        let f = |h: u8| {
            let r = r[usize::from(h)];
            format!("{:.0} ({:.2} MB)", r[0], r[1])
        };
        tracing::debug!(
            "  copy and fill steps per frame, {}: {steps:.0} steps, {mb:.2} MB; in place by the runtime's views {}, \
             by the guards' rule {}, in a heap committed at its reservation {}; on the card {}; through the kernel {kernel:.0}: the destination title memory {}, \
             views not showing every byte {}, the runtime changing the mapping {}, the copy in place faulted {}; \
             no read {}",
            from.name(),
            f(how::VIEWS),
            f(how::GUARDS),
            f(how::HEAPS),
            f(how::CARD),
            f(how::TITLE_DST),
            f(how::NOT_SHOWN),
            f(how::CHANGING),
            f(how::FAULTED),
            f(how::NONE),
        );
    }
}

/// Copies `len` bytes of title memory at `src` to `dst` with the routine's
/// one instruction and nothing asked first: for a source the caller knows
/// committed (the fed heap's memory, `crate::heapfeed`, shown whole by the
/// runtime's views when its card buffer was made, and reserved for the
/// run), or for one that may be gone, where a failed read is the answer
/// (a piece's system copy in the streaming allocator's arena, read by the
/// rectangle expansion at submission: `crate::draw`). False if a page
/// faulted (the vectored handler's backstop; part of `dst` may be
/// written): the caller then reads through the kernel or gives up. `dst`
/// is mapped writable memory of ours of `len` bytes.
#[cfg(target_arch = "x86_64")]
#[inline]
fn safecopy_avx512_read_opt_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("LARP_SAFECOPY_AVX512_READ_OPT").ok().is_some_and(|raw| {
            matches!(raw.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no")
        })
    })
}

/// uses the VEH-guarded temporal AVX-512 copy kernel (`vmovdqu64`,
/// zero `vmovntdq`, zero `_mm_sfence()`) for `len >= 64` inside `safecopy::read`
/// and `safecopy::copy_known` so WB CPU destinations keep cache residency.
#[cfg(target_arch = "x86_64")]
#[inline]
unsafe fn read_in_place_fast(dst: *mut u8, src: *const u8, len: usize) -> bool {
    if safecopy_avx512_read_opt_enabled() && has_avx512f() && len >= 64 {
        // SAFETY: `dst` is mapped writable memory of `len` bytes; `has_avx512f()`
        // verified AVX-512F; faults reading `src` are caught by the VEH backstop.
        return unsafe { larp_read_in_place_avx512_wb(dst, src, len) } == 0;
    }
    // SAFETY: caller guarantees `dst` is mapped writable memory of `len` bytes.
    unsafe { larp_read_in_place(dst, src, len) == 0 }
}

pub(crate) fn copy_known(src: *const u8, dst: *mut u8, len: usize) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        install();
        // SAFETY: `dst` is the caller's mapped writable memory of `len`
        // bytes; a fault reading the source goes to the failure return.
        unsafe { read_in_place_fast(dst, src, len) }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (src, dst, len);
        false
    }
}

/// Copies `len` bytes of title memory at `src` to `dst` in place; false if
/// it did not (the source is not known readable, the runtime is changing
/// the range's mapping, or reads in place are off): the caller then reads
/// through the kernel. `dst` is mapped writable memory of ours of `len`
/// bytes.
///
/// A source that views the runtime mapped show whole is read in place,
/// whoever reads it. The guards' rule
/// ([`crate::watch::read_only_why`]) knows readable only what they made
/// read-only themselves; memory nothing guards would go to the kernel. A
/// view the runtime mapped and told of (`crate::titleviews::title_memory_view`) is
/// committed (`xmem` commits a reserved section's pages before it tells;
/// under Wine the section is committed whole) and read-write, or read-only
/// by the guards' hand; it stays so until the runtime changes the mapping,
/// which it does only under [`crate::watch::title_memory_remapping`] and
/// after taking the view out of the table
/// ([`crate::watch::title_memory_remapped`]). The read holds
/// [`crate::watch::title_memory_reading_now`] across the question and the
/// copy, so a view found there stays mapped until the bytes are read.
///
/// What it assumes, as the guards do: the title changes view memory's
/// mapping and protection only through the runtime. If not, the copy
/// faults, the vectored handler sends it to the failure return, and the
/// kernel reads the range (counted as "the copy faulted").
pub(crate) fn read(src: *const u8, dst: *mut u8, len: usize) -> bool {
    read_mapped::<false>(src, dst, len)
}

/// The same source checks as read, with a write-combined upload destination.
/// A successful streaming copy is fenced before the upload can be published.
pub(crate) fn read_upload(src: *const u8, dst: &mut [u8]) -> bool {
    read_mapped::<true>(src, dst.as_mut_ptr(), dst.len())
}

fn read_mapped<const UPLOAD: bool>(src: *const u8, dst: *mut u8, len: usize) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        install();
        let copy = || {
            if UPLOAD {
                copy_known_wc(src, dst, len)
            } else {
                // SAFETY: the destination is writable. Called only after
                // checking committed heaps or holding a readable mapping.
                unsafe { read_in_place_fast(dst, src, len) }
            }
        };
        // A heap the title committed at its reservation: no view of the
        // runtime's, so nothing there is remapped or guarded and neither is
        // asked.
        if crate::regions::in_committed_heap(src as usize, len) {
            // SAFETY: `dst` is the caller's mapped writable memory of `len`
            // bytes; the source is committed readable memory of the
            // title's for the run (a fault goes to the failure return).
            let done = crate::vmcalls::timed(
                copy,
                |_| crate::vmcalls::Vm::ReadInPlace,
            );
            step_read(if done { how::HEAPS } else { how::FAULTED });
            return done;
        }
        // While the runtime cannot change what the range shows; if it is
        // changing it now, the kernel reads it (and waits for it there).
        let Some(_held) = crate::watch::title_memory_reading_now(src as usize, len) else {
            not_in_place(2, len);
            step_read(how::CHANGING);
            return false;
        };
        // A source that views the runtime mapped show whole, asked while
        // the mapping holds still: a step's or any other reader's.
        let shown = crate::titleviews::shown(src as usize, len);
        let taken = if shown {
            how::VIEWS
        } else {
            // Known readable, asked while the mapping holds still.
            let why = crate::watch::read_only_why(src as usize, len);
            if why != 0 {
                not_in_place(2 + usize::from(why), len);
                step_read(how::NOT_SHOWN);
                return false;
            }
            how::GUARDS
        };
        // SAFETY: `dst` is the caller's mapped writable memory of `len`
        // bytes; the source's pages are committed and read-only by our
        // hand, or shown by views the runtime mapped committed, and stay
        // committed while `_held` is held.
        let done = crate::vmcalls::timed(
            copy,
            |_| crate::vmcalls::Vm::ReadInPlace,
        );
        step_read(if done { taken } else { how::FAULTED });
        done
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (src, dst, len);
        false
    }
}

#[cfg(target_arch = "x86_64")]
#[inline]
fn has_avx512f() -> bool {
    static HAS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HAS.get_or_init(|| std::arch::is_x86_feature_detected!("avx512f"))
}

/// Runtime toggle for R-422 WB-only 256 B dirty-granule diff-copy & WC streaming
/// (`LARP_R422_DIRTY_OPT`, default ON; `"0"`, `"false"`, `"off"`, or `"no"` disable).
#[inline]
pub(crate) fn r422_dirty_opt_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_R422_DIRTY_OPT").ok().is_none_or(|raw| {
            !matches!(raw.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no")
        })
    })
}

/// Copies `len` bytes of title memory at `src` into write-combined (WC) upload
/// memory `dst` without issuing a trailing `_mm_sfence()`. Returns `Some(used_nt)`
/// on success or `None` if a source page faulted.
#[inline]
pub(crate) fn copy_known_wc_unfenced(src: *const u8, dst: *mut u8, len: usize) -> Option<bool> {
    if len == 0 {
        return Some(false);
    }
    #[cfg(target_arch = "x86_64")]
    {
        if r422_dirty_opt_enabled() && has_avx512f() && len >= 64 {
            install();
            // SAFETY: `dst` is caller's mapped writable WC upload memory of `len`
            // bytes; `has_avx512f()` verified AVX-512F; any fault reading `src` is
            // caught by the VEH backstop and returns `1`.
            return if unsafe { larp_read_in_place_avx512_wc_unfenced(dst, src, len) } == 0 {
                Some(len >= 256)
            } else {
                // A late source fault can leave streaming stores pending.
                // Complete them before the caller retries through the kernel.
                if len >= 256 {
                    // SAFETY: `sfence` is part of baseline SSE2 on x86_64.
                    unsafe { std::arch::x86_64::_mm_sfence() };
                }
                None
            };
        }
        if copy_known(src, dst, len) {
            Some(false)
        } else {
            None
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (src, dst, len);
        None
    }
}

/// Copies `len` bytes of title memory at `src` into write-combined (WC) upload
/// memory `dst` using VEH-guarded 64 B Peel-Align-Stream-Tail `vmovntdq` for
/// `>= 256` B, issuing `_mm_sfence()` when NT stores were executed.
#[inline]
pub(crate) fn copy_known_wc(src: *const u8, dst: *mut u8, len: usize) -> bool {
    match copy_known_wc_unfenced(src, dst, len) {
        Some(used_nt) => {
            #[cfg(target_arch = "x86_64")]
            if used_nt {
                // SAFETY: `sfence` is part of baseline SSE2 on x86_64.
                unsafe { std::arch::x86_64::_mm_sfence() };
            }
            #[cfg(not(target_arch = "x86_64"))]
            let _ = used_nt;
            true
        }
        None => false,
    }
}

/// Granule size (256 B) for WB-only single-pass dirty-granule diff-copy.
pub(crate) const WB_DIFF_GRANULE: usize = 256;
/// Maximum byte length handled in a single [`diff_copy_wb`] call (64 KiB = 256 granules).
pub(crate) const WB_DIFF_MAX_BYTES: usize = 256 * WB_DIFF_GRANULE;

/// Outcome of a single-pass WB-only 256 B-granule [`diff_copy_wb`] call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DiffCopyWbResult {
    /// Bit `i` is set iff 256 B granule `i` differed and was written to `dst`.
    pub(crate) mask: [u64; 4],
    /// Total byte length covered by the call (`<= WB_DIFF_MAX_BYTES`).
    pub(crate) len: usize,
}

/// Result of [`diff_copy_wb`], explicitly distinguishing pre-check skips (zero
/// writes to `dst`) from mid-chunk or tail VEH faults (where `dst` may have
/// been partially mutated).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiffCopyWbOutcome {
    Done(DiffCopyWbResult),
    Skipped,
    Faulted,
}

impl DiffCopyWbResult {
    #[inline]
    pub(crate) fn is_all_clean(&self) -> bool {
        (self.mask[0] | self.mask[1] | self.mask[2] | self.mask[3]) == 0
    }

    /// Invokes `f(start_byte, end_byte)` for each coalesced run of dirty
    /// 256 B granules in `[0, self.len)`, bridging clean gaps of at most
    /// `max_gap_granules` granules.
    pub(crate) fn for_each_dirty_run(&self, max_gap_granules: usize, mut f: impl FnMut(usize, usize)) {
        let mut run: Option<(usize, usize)> = None;
        for (w_idx, &word_init) in self.mask.iter().enumerate() {
            let mut word = word_init;
            while word != 0 {
                let bit = word.trailing_zeros() as usize;
                word &= word - 1;
                let g = (w_idx << 6) + bit;
                match &mut run {
                    Some((_, end_g)) if g <= *end_g + max_gap_granules => {
                        *end_g = g + 1;
                    }
                    Some((start_g, end_g)) => {
                        let s = (*start_g) * WB_DIFF_GRANULE;
                        let e = ((*end_g) * WB_DIFF_GRANULE).min(self.len);
                        if s < e {
                            f(s, e);
                        }
                        *start_g = g;
                        *end_g = g + 1;
                    }
                    None => {
                        run = Some((g, g + 1));
                    }
                }
            }
        }
        if let Some((start_g, end_g)) = run {
            let s = start_g * WB_DIFF_GRANULE;
            let e = (end_g * WB_DIFF_GRANULE).min(self.len);
            if s < e {
                f(s, e);
            }
        }
    }
}

#[cfg(any(target_arch = "x86_64", test))]
#[inline]
fn diff_copy_wb_run(
    dst: *mut u8,
    len: usize,
    mut full_fn: impl FnMut(*mut u8, usize, *mut u64) -> u32,
    mut tail_fn: impl FnMut(*mut u8, usize, usize) -> u32,
) -> DiffCopyWbOutcome {
    let mut mask = [0u64; 4];
    let full = len / WB_DIFF_GRANULE;
    let rem = len - full * WB_DIFF_GRANULE;
    if full > 0 && full_fn(dst, full, mask.as_mut_ptr()) != 0 {
        return DiffCopyWbOutcome::Faulted;
    }
    if rem > 0 {
        let off = full * WB_DIFF_GRANULE;
        let mut tail = [0u8; WB_DIFF_GRANULE];
        if tail_fn(tail.as_mut_ptr(), off, rem) != 0 {
            return DiffCopyWbOutcome::Faulted;
        }
        // SAFETY: `dst + off..len` is caller's mapped WB PC-RAM.
        let dst_tail = unsafe { std::slice::from_raw_parts_mut(dst.add(off), rem) };
        if dst_tail != &tail[..rem] {
            dst_tail.copy_from_slice(&tail[..rem]);
            mask[full >> 6] |= 1u64 << (full & 63);
        }
    }
    DiffCopyWbOutcome::Done(DiffCopyWbResult { mask, len })
}

/// VEH-guarded single-pass WB-only 256 B-granule diff-copy from title memory
/// `src` into **write-back (WB) PC-RAM** `dst` (`len <= 64 KiB`).
/// **NEVER** call with write-combined (WC) `dst`!
pub(crate) fn diff_copy_wb(src: *const u8, dst: *mut u8, len: usize) -> DiffCopyWbOutcome {
    if len == 0 {
        return DiffCopyWbOutcome::Done(DiffCopyWbResult { mask: [0; 4], len: 0 });
    }
    if len > WB_DIFF_MAX_BYTES {
        return DiffCopyWbOutcome::Skipped;
    }
    #[cfg(target_arch = "x86_64")]
    {
        if !has_avx512f() {
            return DiffCopyWbOutcome::Skipped;
        }
        let in_heap = crate::regions::in_committed_heap(src as usize, len);
        let _held = if in_heap {
            None
        } else {
            let Some(held) = crate::watch::title_memory_reading_now(src as usize, len) else {
                return DiffCopyWbOutcome::Skipped;
            };
            if !crate::titleviews::shown(src as usize, len) && crate::watch::read_only_why(src as usize, len) != 0 {
                return DiffCopyWbOutcome::Skipped;
            }
            Some(held)
        };
        install();
        diff_copy_wb_run(
            dst,
            len,
            |d, full, mask_ptr| {
                crate::vmcalls::timed(
                    || unsafe { larp_diff_copy_wb_avx512(d, src, full, mask_ptr) },
                    |_| crate::vmcalls::Vm::ReadInPlace,
                )
            },
            |tail_ptr, off, rem| unsafe { larp_read_in_place(tail_ptr, src.add(off), rem) },
        )
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (src, dst, len);
        DiffCopyWbOutcome::Skipped
    }
}
