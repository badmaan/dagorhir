//! Fences: a 64-bit value and the events waiting for it. Nothing runs on a
//! GPU yet, so only signals (the title's, later our queues') move one.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::object::{self, E_NOTIMPL, FENCE, HRESULT, Iid, Object, S_OK, Table, This, guid};
use crate::resource::PAGEABLE_IIDS;

pub(crate) const FENCE_IIDS: [Iid; 4] = [
    guid(
        0x0a753dcf,
        0xc4d8,
        0x4b91,
        [0xad, 0xf6, 0xbe, 0x5a, 0x60, 0xd9, 0x5a, 0x76],
    ),
    PAGEABLE_IIDS[0],
    PAGEABLE_IIDS[1],
    PAGEABLE_IIDS[2],
];

#[repr(C)]
struct Fence {
    object: Object,
    /// Titles also read it straight from memory, at the fence's GPU
    /// address.
    value: AtomicU64,
    flags: u32,
    /// Title waits registered for this fence's value word.
    address_waiters: AtomicU64,
    /// Events to set once the value reaches theirs (handles as integers).
    waiters: Mutex<Vec<(u64, usize)>>,
}

fn fence<'a>(this: This) -> &'a Fence {
    // SAFETY: called from fence methods only.
    unsafe { &*this.cast::<Fence>() }
}

pub(crate) extern "system" fn create(
    _: This,
    initial: u64,
    flags: u32,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    tracing::debug!(initial, flags, "fence: made");
    let fence = Box::new(Fence {
        object: Object::new(&FUNCTIONS),
        value: AtomicU64::new(initial),
        flags,
        address_waiters: AtomicU64::new(0),
        waiters: Mutex::new(Vec::new()),
    });
    object::hand_out(FENCE, fence, iid, &FENCE_IIDS, out)
}

fn set_event(event: usize) {
    // SAFETY: the title passed an event handle.
    unsafe { windows_sys::Win32::System::Threading::SetEvent(event as *mut c_void) };
}

pub(crate) type WakeAddress = unsafe extern "system" fn(*const c_void);
pub(crate) type WaitAddress = unsafe extern "system" fn(*const c_void, *const c_void, usize, u32) -> i32;

static ADDRESS_WAIT: OnceLock<Option<(WaitAddress, WakeAddress)>> = OnceLock::new();

pub(crate) fn address_wait() -> Option<&'static (WaitAddress, WakeAddress)> {
    ADDRESS_WAIT.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
        let name = windows::core::w!("api-ms-win-core-synch-l1-2-0.dll");
        // SAFETY: the names are terminated and the API set stays loaded for the process.
        unsafe {
            let mut module = GetModuleHandleW(name.as_ptr());
            if module.is_null() {
                module = LoadLibraryW(name.as_ptr());
            }
            if module.is_null() {
                return None;
            }
            type Procedure = unsafe extern "system" fn() -> isize;
            let wait = GetProcAddress(module, c"WaitOnAddress".as_ptr().cast())?;
            let wake = GetProcAddress(module, c"WakeByAddressAll".as_ptr().cast())?;
            Some((std::mem::transmute::<Procedure, WaitAddress>(wait), std::mem::transmute::<Procedure, WakeAddress>(wake)))
        }
    }).as_ref()
}

/// Waits for the title's standard 56-bit wrapping fence comparison. Returns
/// false for an unrecognized fence or if the title must handle its error value.
///
/// # Safety
/// A non-null object is a live graphics interface for the duration of the wait.
pub unsafe fn wait_title(object: *const c_void, expected: u64) -> bool {
    if object.is_null() {
        return false;
    }
    // SAFETY: the first pointer is the live interface's function table.
    if unsafe { *object.cast::<*const *const ()>() } != FUNCTIONS.0.as_ptr() {
        return false;
    }
    let fence = fence(object.cast());
    let value = &fence.value;
    // Most waits are already satisfied. Honor the title's sentinel and
    // modulo-56 comparison before going to the OS.
    for _ in 0..64 {
        let observed = value.load(Ordering::Acquire);
        if observed == u64::MAX {
            return false;
        }
        if observed.wrapping_sub(expected) & (1 << 55) == 0 {
            return true;
        }
        std::hint::spin_loop();
    }
    let Some(&(wait, _)) = address_wait() else {
        return false;
    };
    let _zone = larp_tracy::zone!("title fence: wait for value");
    // Publish the waiter before re-reading the value. A racing signal
    // either sees a waiter or the waiter sees the signaled value.
    fence.address_waiters.fetch_add(1, Ordering::SeqCst);
    let result = wait_for_title_value(value, expected, wait);
    fence.address_waiters.fetch_sub(1, Ordering::SeqCst);
    result
}

fn wait_for_title_value(value: &AtomicU64, expected: u64, wait: WaitAddress) -> bool {
    let address = (value as *const AtomicU64).cast::<c_void>();
    loop {
        let observed = value.load(Ordering::SeqCst);
        if observed == u64::MAX {
            return false;
        }
        if observed.wrapping_sub(expected) & (1 << 55) == 0 {
            return true;
        }
        // SAFETY: the two aligned words are readable for the call. set() wakes
        // this address. The timeout also covers writes through the title's
        // mapped fence address, which have no notification.
        unsafe { wait(address, (&raw const observed).cast(), size_of::<u64>(), 1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "system" fn observe_change(address: *const c_void, observed: *const c_void, _: usize, _: u32) -> i32 {
        // The wait sees the same live word the title reads.
        let value = unsafe { &*address.cast::<AtomicU64>() };
        let observed = unsafe { *observed.cast::<u64>() };
        value.store(observed.wrapping_add(2), Ordering::Release);
        1
    }

    #[test]
    fn title_wait_rechecks_after_waking_and_handles_the_error_sentinel() {
        let crossing = AtomicU64::new((1 << 56) - 1);
        assert!(wait_for_title_value(&crossing, 1, observe_change));
        assert_eq!(crossing.load(Ordering::Relaxed), (1 << 56) + 1);

        let failing = AtomicU64::new(u64::MAX - 2);
        assert!(!wait_for_title_value(&failing, 0, observe_change));
        assert_eq!(failing.load(Ordering::Relaxed), u64::MAX);
    }
}

extern "system" fn query(this: This, iid: *const Iid, out: *mut This) -> HRESULT {
    object::answer(
        FENCE,
        iid,
        object::is(iid, &FENCE_IIDS).then_some(this),
        out,
    )
}
extern "system" fn release(this: This) -> u32 {
    object::release_boxed::<Fence>(this)
}

/// An owned COM reference to a [`Fence`], keeping it alive while a queue holds
/// a wait or signal (or a deferred late signal) against it even if the title
/// releases its own reference first.
pub(crate) struct FenceRef(usize);

impl FenceRef {
    /// Retains an additional COM reference to `this` (a live [`Fence`]).
    pub(crate) fn retain(this: This) -> Self {
        object::add_ref(this);
        Self(this as usize)
    }

    pub(crate) fn as_this(&self) -> This {
        self.0 as This
    }

    pub(crate) fn addr(&self) -> usize {
        self.0
    }
}

impl Drop for FenceRef {
    fn drop(&mut self) {
        release(self.as_this());
    }
}
/// The title's call: the value.
extern "system" fn completed(this: This) -> u64 {
    let _zone = larp_tracy::zone_fine!("fence: completed value");
    fence(this).value.load(Ordering::Acquire)
}
/// The value, for the layer's own looks.
pub(crate) fn value(this: This) -> u64 {
    fence(this).value.load(Ordering::Acquire)
}
extern "system" fn set_event_on_completion(this: This, value: u64, event: *mut c_void) -> HRESULT {
    let _zone = larp_tracy::zone!("fence: SetEventOnCompletion");
    let _spike_fence = crate::host::spike_diag_timer_fence_wait();
    let fence = fence(this);
    if fence.value.load(Ordering::Acquire) >= value {
        if !event.is_null() {
            set_event(event as usize);
        }
        return S_OK;
    }
    if event.is_null() {
        // With submissions sent to the card and not waited for
        // (`crate::host::late`) the signal may be behind them: they are
        // settled, which sets it.
        if crate::host::late() {
            crate::host::settle_for_fence();
            if fence.value.load(Ordering::Acquire) >= value {
                return S_OK;
            }
            tracing::warn!(value, "fence: a blocking wait (no event) is not implemented; refused");
            return E_NOTIMPL;
        }
        // shortcut: a null event means "block until reached"; nothing can
        // reach it while no GPU work runs, so fail instead of hanging.
        tracing::warn!(value, "fence: a blocking wait (no event) is not implemented; refused");
        return E_NOTIMPL;
    }
    let mut waiters = fence.waiters.lock().unwrap_or_else(|e| e.into_inner());
    // A signal may have reached the value since the lock-free load.
    if fence.value.load(Ordering::Acquire) >= value {
        drop(waiters);
        set_event(event as usize);
    } else {
        waiters.push((value, event as usize));
        #[cfg(feature = "diagnostics")]
        crate::copystat::fence_asked(event as usize);
    }
    S_OK
}
/// Moves the fence to `value` and sets the events that waited for it.
pub(crate) fn set(this: This, value: u64) {
    let fence = fence(this);
    let mut waiters = fence.waiters.lock().unwrap_or_else(|e| e.into_inner());
    fence.value.store(value, Ordering::SeqCst);
    if fence.address_waiters.load(Ordering::SeqCst) != 0
        && let Some(Some((_, wake))) = ADDRESS_WAIT.get()
    {
        // SAFETY: the fence is live and its value was just published.
        unsafe { wake((&raw const fence.value).cast()) };
    }
    crate::framewaits::reached(this as usize, value);
    waiters.retain(|&(wanted, event)| {
        let reached = wanted <= value;
        if reached {
            set_event(event);
            #[cfg(feature = "diagnostics")]
            crate::copystat::fence_set(event);
        }
        !reached
    });
}
pub(crate) extern "system" fn signal(this: This, value: u64) -> HRESULT {
    set(this, value);
    // A queue may have waited for it: what it held runs now.
    crate::queue::release_held(false, crate::queue::Releaser::Fence);
    S_OK
}

extern "system" fn creation_flags(this: This) -> u32 {
    fence(this).flags
}
/// Where the value lives (GPU addresses are CPU addresses).
extern "system" fn gpu_address(this: This) -> u64 {
    (&raw const fence(this).value) as u64
}

/// IUnknown 3, object 4, device child 1, fence 3, fence 1 (2, a console
/// one among them).
static FUNCTIONS: Table<24> = {
    let mut f = object::d3d12_object(object::missing_table::<FENCE, 24>());
    f[0] = query as *const ();
    f[2] = release as *const ();
    f[7] = object::parent_device as *const (); // 0x38
    f[8] = completed as *const (); // 0x40
    f[9] = set_event_on_completion as *const (); // 0x48
    f[10] = signal as *const (); // 0x50
    f[11] = creation_flags as *const (); // 0x58
    f[12] = gpu_address as *const (); // 0x60
    Table(f)
};
