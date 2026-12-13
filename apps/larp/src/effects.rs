//! Two of ZiZc3's visual effects as ported by Darner
//! (`darner-loader`, GPL-3.0): no vignette when aiming or moving fast
//! (`LARP_NO_AIM_VIGNETTE=1`) and no lens flare (`LARP_NO_LENS_FLARE=1`). Each is off without
//! its switch, and each compares the title's bytes first: another build of the title is left
//! alone.
//!
//! What the title does (build 1.0.2.1, image offsets): +0x496970 applies
//! the exposure spot meter's modifiers by the camera's state, `SPOTMETER_aiming` when aiming and
//! `SPOTMETER_fast` when moving fast. Both bring a black vignette and move the spot the exposure
//! is metered on. Both blocks are skipped: the `jne` ahead of each becomes `jmp`.
//!
//! Lens flare: +0x494db0 runs the frame's post-effect modifiers, and at +0x494dcb calls
//! +0x494eb0 (performance mode's). That call goes to [`flare_slot`], which makes it, then applies
//! `PhotoMode_LensFlaresMin` (`postfx_lens_flares_intensity` 0) at full strength, every frame.

use std::sync::OnceLock;

/// `cmp byte [rip+...], 1 ; jne +27h`: `SPOTMETER_aiming`'s block.
const AIM: (usize, &[u8]) = (0x49_6aaf, &[0x80, 0x3d, 0xf6, 0x0f, 0x70, 0x07, 0x01, 0x75, 0x27]);
/// `test al, 40h ; sete cl ; or cl, bl ; test cl, 1 ; jne +43h`: `SPOTMETER_fast`'s block.
const FAST: (usize, &[u8]) = (0x49_6b47, &[0xa8, 0x40, 0x0f, 0x94, 0xc1, 0x08, 0xd9, 0xf6, 0xc1, 0x01, 0x75, 0x43]);

/// `mov rcx, [rip+...] ; call +0x494eb0`: the lens-flare slot's call.
const FLARE_CALL_AT: usize = 0x49_4dc4;
const FLARE_CALL: [u8; 12] = [0x48, 0x8b, 0x0d, 0xc5, 0xab, 0x6e, 0x0a, 0xe8, 0xe0, 0x00, 0x00, 0x00];
/// The function it calls (performance mode's modifiers).
const FLARE_SLOT: usize = 0x49_4eb0;
/// Finds a modifier by hash in a set.
const FIND: usize = 0x49_4d20;
/// Applies a modifier to this frame.
const APPLY: usize = 0x52a_9890;
/// The modifier set.
const SET: usize = 0xab4_68c0;
/// joaat("photomode_lensflaresmin").
const LENS_FLARES_MIN: u32 = 0x17e9_ad94;

fn asked(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| v == "1")
}

/// The image's bytes at `at`, if they are `bytes`.
fn matches(base: usize, size: usize, at: usize, bytes: &[u8]) -> bool {
    if at.checked_add(bytes.len()).is_none_or(|end| end > size) {
        return false;
    }
    // SAFETY: inside the mapped image (checked against its size).
    unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) == bytes }
}

/// Applies what the switches ask to the title image of `size` bytes at `base`. Call before the
/// title runs.
pub fn install(base: usize, size: usize) {
    if asked("LARP_NO_AIM_VIGNETTE") {
        println!("title patch    {}", aim_vignette(base, size));
    }
    if asked("LARP_NO_LENS_FLARE") {
        println!("title patch    {}", lens_flare(base, size));
    }
}

fn aim_vignette(base: usize, size: usize) -> String {
    if !matches(base, size, AIM.0, AIM.1) || !matches(base, size, FAST.0, FAST.1) {
        return "LARP_NO_AIM_VIGNETTE left out: the title's bytes are not the ones expected (another build?)".into();
    }
    for (at, bytes) in [AIM, FAST] {
        let jne = base + at + bytes.len() - 2;
        // SAFETY: a `jne rel8` of this image, compared above; `jmp rel8` may stand there; no
        // title code runs yet.
        if let Err(e) = unsafe { larp_loader::patch(jne, &[0x75], &[0xeb]) } {
            return format!("LARP_NO_AIM_VIGNETTE: title+{:#x} not patched: {e}", jne - base);
        }
    }
    "no vignette when aiming or moving fast (LARP_NO_AIM_VIGNETTE=1)".into()
}

/// The title's base, for [`flare_slot`].
static BASE: OnceLock<usize> = OnceLock::new();

/// Stands in for the title's call of performance mode's modifiers (+0x494eb0): makes it with the
/// same arguments, then applies `PhotoMode_LensFlaresMin` at full strength. (The register
/// arguments are passed on as they came; the title loads only `rcx` for it.)
extern "system" fn flare_slot(a: u64, b: u64, c: u64, d: u64) -> u64 {
    let base = *BASE.get().expect("set before the call is aimed here");
    type Slot = extern "system" fn(u64, u64, u64, u64) -> u64;
    type Find = extern "system" fn(usize, u32) -> usize;
    type Apply = extern "system" fn(usize, f32, i32);
    // SAFETY: functions of this exact image (its bytes compared at the call), with the
    // signatures its own calls give them, called on the title's thread as it calls them.
    unsafe {
        let slot: Slot = std::mem::transmute(base + FLARE_SLOT);
        let find: Find = std::mem::transmute(base + FIND);
        let apply: Apply = std::mem::transmute(base + APPLY);
        let out = slot(a, b, c, d);
        let modifier = find(base + SET, LENS_FLARES_MIN);
        if modifier != 0 {
            apply(modifier, 1.0, -1);
        }
        out
    }
}

fn lens_flare(base: usize, size: usize) -> String {
    if !matches(base, size, FLARE_CALL_AT, &FLARE_CALL) {
        return "LARP_NO_LENS_FLARE left out: the title's bytes are not the ones expected (another build?)".into();
    }
    let _ = BASE.set(base);
    let call = base + FLARE_CALL_AT + 7;
    let old: [u8; 5] = FLARE_CALL[7..].try_into().expect("five bytes");
    // SAFETY: a direct call of this image, compared above; the hook has the called function's
    // (register) arguments and return; no title code runs yet.
    match unsafe { larp_loader::call_site(call, &old, flare_slot as *const () as usize) } {
        Ok(()) => "no lens flare (LARP_NO_LENS_FLARE=1)".into(),
        Err(e) => format!("LARP_NO_LENS_FLARE: title+{:#x} not patched: {e}", call - base),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sites_are_the_ones_darner_names() {
        // The jne opcodes are the last two bytes but one of each site.
        assert_eq!(AIM.1[AIM.1.len() - 2], 0x75);
        assert_eq!(FAST.1[FAST.1.len() - 2], 0x75);
        // The title's own call goes to the slot: rel32 after the E8 at +7.
        let rel = i32::from_le_bytes(FLARE_CALL[8..12].try_into().unwrap());
        assert_eq!((FLARE_CALL_AT + 12) as i64 + i64::from(rel), FLARE_SLOT as i64);
    }

    #[test]
    fn other_bytes_are_left_alone() {
        let image = vec![0xccu8; FAST.0 + 0x100];
        let base = image.as_ptr() as usize;
        assert!(!matches(base, image.len(), AIM.0, AIM.1));
        assert!(!matches(base, 16, AIM.0, AIM.1));
        assert!(aim_vignette(base, image.len()).contains("left out"));
        assert!(lens_flare(base, image.len()).contains("left out"));
    }
}
