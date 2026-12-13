//! Unused, zeroed committed 64 KiB UAV buffers. Once claimed, a resource
//! belongs entirely to its caller and never returns to the reserve.

use std::sync::{Mutex, OnceLock, mpsc};
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

const SIZE: u64 = 64 << 10;
const READY: usize = 8;
const REFILL_AT: usize = READY / 2;

struct Reserve {
    ready: Mutex<Vec<ID3D12Resource>>,
    refill: mpsc::SyncSender<()>,
}

pub(super) fn take(size: u64) -> Option<ID3D12Resource> {
    if size != SIZE {
        return None;
    }
    static RESERVE: OnceLock<Option<Reserve>> = OnceLock::new();
    let reserve = RESERVE.get_or_init(|| {
        if !std::env::var_os("LARP_OWNED_COMMITTED_RESERVE").is_some_and(|v| v == "1") {
            return None;
        }
        let (refill, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new().name("larp-owned-reserve".into()).spawn(move || {
            if let Some(reserve) = RESERVE.wait() {
                worker(reserve, receiver);
            }
        }).ok()?;
        Some(Reserve { ready: Mutex::new(Vec::with_capacity(READY)), refill })
    }).as_ref()?;
    let (buffer, refill) = {
        let mut ready = reserve.ready.try_lock().ok()?;
        let buffer = ready.pop();
        (buffer, ready.len() < REFILL_AT)
    };
    if refill {
        let _ = reserve.refill.try_send(());
    }
    if buffer.is_some() {
        let _zone = larp_tracy::zone!("title buffer: use precreated committed buffer");
    }
    buffer
}

fn worker(reserve: &Reserve, receiver: mpsc::Receiver<()>) {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: the current worker's pseudo-handle.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    larp_tracy::thread_name("larp-owned-reserve");
    let desc = super::owned_buffer_desc(SIZE);
    while receiver.recv().is_ok() {
        let Some(device) = super::host().and_then(|host| host.device10()) else { continue };
        for _ in 0..READY {
            let missing = reserve.ready.lock().unwrap_or_else(|e| e.into_inner()).len() < READY;
            if !missing || !crate::cardmem::figures().is_some_and(|f| f.used.saturating_add(SIZE * READY as u64) <= f.target()) {
                break;
            }
            let _zone = larp_tracy::zone!("title buffer: precreate committed buffer");
            let Some(buffer) = super::make_committed_owned_buffer(device, &desc, SIZE) else { break };
            // Only this thread inserts; demand can only drain the reserve.
            reserve.ready.lock().unwrap_or_else(|e| e.into_inner()).push(buffer);
        }
    }
}
