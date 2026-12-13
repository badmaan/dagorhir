//! Speculate on the blob directory during device creation. Keep the
//! result private until the live adapter's full identity selects this
//! exact directory. Any change to the cache tree means a fresh scan.

use std::os::windows::ffi::OsStrExt;
use std::thread::JoinHandle;
use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT},
    Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
        FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification,
        FindFirstChangeNotificationW,
    },
    System::Threading::WaitForSingleObject,
};

use super::{DIR, Index, Instant, Mutex, Path, PathBuf, WindowsIdentity, blobs_on, native_entries};

struct Watch(HANDLE);

// SAFETY: a change notification can be polled and closed by any thread.
// This object owns the handle exclusively until dropped.
unsafe impl Send for Watch {}

impl Watch {
    fn new(root: &Path) -> Option<Self> {
        let path: Vec<u16> = root.as_os_str().encode_wide().chain([0]).collect();
        let notify = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_ATTRIBUTES;
        // SAFETY: root is a terminated UTF-16 path valid throughout the call.
        let handle = unsafe { FindFirstChangeNotificationW(path.as_ptr(), 1, notify) };
        (handle != INVALID_HANDLE_VALUE && !handle.is_null()).then(|| Self(handle))
    }

    fn unchanged(&self) -> bool {
        // SAFETY: poll only. A signalled handle or an error rejects the scan.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: this is the unique owner of the notification handle.
        unsafe { FindCloseChangeNotification(self.0) };
    }
}

struct Scan {
    dir: PathBuf,
    watch: Watch,
    worker: JoinHandle<Index>,
}

static EARLY: Mutex<Option<Scan>> = Mutex::new(None);

pub(crate) fn start(vendor: u32, identity: impl FnOnce() -> Option<WindowsIdentity>) {
    if vendor != 0x10de || cfg!(feature = "diagnostics")
        || !std::env::var_os("LARP_PIPELINE_EARLY_INDEX").is_none_or(|v| v == "1")
        || !blobs_on()
    {
        return;
    }
    let Some(root) = DIR.get().filter(|p| p.is_absolute()) else { return };
    let mut slot = EARLY.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return;
    }
    let Some(identity) = identity() else { return };
    let dir = native_entries(root, identity);
    // Watch the parent as well as the buckets, including renames of
    // the scoped directory and appends to blob-keys.txt.
    let Some(watch) = Watch::new(root) else { return };
    let path = dir.clone();
    if let Ok(worker) = std::thread::Builder::new().name("larp-blob-index".into()).spawn(move || Index::read(&path)) {
        *slot = Some(Scan { dir, watch, worker });
    }
}

pub(super) fn take(dir: Option<&Path>) -> Option<Index> {
    let scan = EARLY.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    if dir != Some(&scan.dir) {
        return None;
    }
    // A scan still running replaces the synchronous scan here. It does
    // no driver work and holds no locks needed by the consumer.
    let started = Instant::now();
    let result = scan.worker.join().ok()?;
    let valid = scan.watch.unchanged();
    tracing::info!(valid, join_ms = started.elapsed().as_millis() as u64,
        early_ms = result.total_ms, "pipeline blobs: device creation overlap");
    valid.then_some(result)
}
