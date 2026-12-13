//! The common mesh branch of the title's geometry setup. Retain the
//! original function for other pipelines and vertex-stream changes.
use super::{AtomicUsize, Ordering, RETAIL_BUILD};

const ORIGINAL: usize = 0x4e3_4030;
const SET_ROOT: usize = 0x4f8_0240;
const SET_SLOT: usize = 0x555_ee70;
static BASE: AtomicUsize = AtomicUsize::new(0);

#[inline(always)]
unsafe fn get<T: Copy>(address: usize) -> T {
    // SAFETY: the caller supplies a live title field.
    unsafe { (address as *const T).read_unaligned() }
}

unsafe extern "system" fn prepare(draw: usize) -> u32 {
    type Prepare = unsafe extern "system" fn(usize) -> u32;
    type SetRoot = unsafe extern "system" fn(usize, usize, u64) -> u64;
    type SetSlot = unsafe extern "system" fn(usize, usize);
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: both checked callers pass a live geometry record. These are
    // title-owned records, distinct from the thread's recording context.
    // Check all preconditions before changing any field. The original entry
    // is never detoured, so failures cannot recurse through this hook.
    unsafe {
        let original: Prepare = std::mem::transmute(base + ORIGINAL);
        let tls = super::title_tls_block();
        if tls == 0 || get::<u8>(tls + 8) == 0 {
            return original(draw);
        }
        let ctx = get::<usize>(tls + 0x12a8);
        let state = get::<usize>(ctx + 0x12328);
        let pipeline = get::<usize>(state + 8);
        const MESH: u64 = 3 << 56;
        if pipeline == 0 || get::<u64>(pipeline + 0x50) & MESH != MESH || get::<u32>(ctx + 0x12530) != 0 {
            return original(draw);
        }
        let mesh = get::<usize>(draw + 0x40);
        if mesh == 0 {
            return original(draw);
        }
        // Start the independent root and mesh lookups together. The mesh
        // pointer is used only for a cache hint until after the root setter.
        let buffer = get::<usize>(draw + 8);
        use std::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
        let owner = get::<usize>(mesh);
        _mm_prefetch(owner.wrapping_add(0x28) as *const i8, _MM_HINT_T0);
        let address = get::<usize>(buffer + 0x38);
        let mode = get::<u8>(state + 0x79);
        if get::<u8>(ctx + 0x1237d) != mode {
            ((ctx + 0x1237d) as *mut u8).write(mode);
            let dirty = (ctx + 0x12520) as *mut u64;
            let change = u64::from(get::<u8>(ctx + 0x123fd) != mode) << 18;
            dirty.write_unaligned((dirty.read_unaligned() & !(1 << 18)) | change);
        }
        if get::<usize>(ctx + 0x12320) != 0 {
            ((ctx + 0x12320) as *mut usize).write_unaligned(0);
            *((ctx + 0x12522) as *mut u8) |= 0x80;
        }
        // +33ec3, including the write of zero when already clear.
        ((ctx + 0x12530) as *mut u32).write_unaligned(0);
        if address != get::<usize>(ctx + 0xda40) {
            let count = get::<u32>(buffer + 8);
            let stride = u32::from(get::<u16>(buffer + 12) & 0xfff);
            // Use the title entry replaced by pieces::install. This also
            // releases the transient page and tells rootsize about the view.
            let set: SetRoot = std::mem::transmute(base + SET_ROOT);
            set(ctx, address, u64::from(count.wrapping_mul(stride)));
        }
        let mesh = get::<usize>(draw + 0x40);
        let value = get::<usize>(get::<usize>(mesh) + 0x28);
        // Preserve every descriptor-slot update, release and dirty bit.
        // The title's CRT guard can only need initialization at entry.
        let bind: SetSlot = std::mem::transmute(base + SET_SLOT);
        bind(get::<usize>(tls + 0x12a8), value);
        2
    }
}

pub(super) fn install(hash: &str, base: usize) {
    if hash != RETAIL_BUILD || !std::env::var_os("LARP_TITLE_MESH_BIND").is_some_and(|v| v == "1") {
        return;
    }
    let Some(index) = larp_loader::title_tls_index() else { return };
    // SAFETY: the identified title is mapped, loader TLS redirects and the
    // required piece-address loads are installed, and execution hasn't begun.
    let bytes = |at: usize, len: usize| unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) };
    let mut body = bytes(0x3_3cc0, 0x2ad).to_vec();
    if index != 0 {
        // Normalize only the seven known loader calls. Verify every call
        // resolves to the same thunk page at the expected register offset.
        let mut page = None;
        for (i, reg) in [(0x18, 1), (0x34, 0), (0x5f, 1), (0x10b, 1), (0x14c, 1), (0x213, 1), (0x266, 1)] {
            let call = &mut body[i..i + 9];
            let rel = i32::from_le_bytes(call[1..5].try_into().unwrap());
            let dest = (base + 0x3_3cc0 + i + 5).wrapping_add_signed(rel as isize);
            let start = dest.wrapping_sub(reg * 32);
            if call[0] != 0xe8 || call[5..] != [0x0f, 0x1f, 0x40, 0] || start & 4095 != 0
                || page.replace(start).is_some_and(|old| old != start)
            {
                tracing::warn!("mesh setup TLS redirect differs, retaining original");
                return;
            }
            call.copy_from_slice(&[0x65, 0x48, 0x8b, 4 + (reg as u8) * 8, 0x25, 0x58, 0, 0, 0]);
        }
    }
    let mut checked = blake3::Hasher::new();
    checked.update(&body);
    for (at, n) in [(0x3_444c, 20), (0x4d9_db40, 7), (ORIGINAL, 28), (SET_SLOT, 87), (0x5_5e81, 10), (0x6_b24d, 11)] {
        checked.update(bytes(at, n));
    }
    if checked.finalize().to_hex().as_str() != "eb63aee29e1229a59fbabdc4251f1c982dda5c99bb35d9943bfcc1d94c9cea7a"
        || bytes(SET_ROOT, 1) != [0xe9] || bytes(0x6e0_8b2c, 4) != [0; 4]
    {
        tracing::warn!("mesh setup code differs, retaining original");
        return;
    }
    BASE.store(base, Ordering::Release);
    for (at, call) in [(0x5_5e84, [0xe8, 0xa7, 0xe1, 0xdd, 4]), (0x6_b250, [0xe8, 0xdb, 0x8d, 0xdc, 4])] {
        // SAFETY: either call independently accepts the same ABI and has
        // the full original path available. Failure leaves it unchanged.
        match unsafe { larp_loader::call_site(base + at, &call, prepare as *const () as usize) } {
            Ok(()) => tracing::info!(at, "title mesh setup placed"),
            Err(error) => tracing::warn!(at, %error, "title mesh setup unavailable"),
        }
    }
}
