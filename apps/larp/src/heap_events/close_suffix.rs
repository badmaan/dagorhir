//! A graphics context's last page may be almost empty. Its allocations
//! descend from the page end (0x4d9d9a0) and the GPU only reads this pool.
//! Observe the final cursor after the close and any pending barrier flush,
//! immediately before 0x4daa164 clears it and drops the context reference.
//! A page retired earlier, or kept for a kick, has no such proof.
use super::*;

const IMAGE: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SITE: usize = 0x4da_a11b;
const CLOSE: usize = 0x7270;
const CALL: [u8; 5] = [0xe8, 0x50, 0xd1, 0x25, 0xfb];

struct State {
    pages: Box<[Mutex<Page>]>,
    report: bool,
}

#[derive(Default)]
struct Page {
    closed: Option<Closed>,
    previous: Option<(usize, u32)>,
    snapshot: Vec<u8>,
}

struct Closed {
    record: usize,
    generation: u32,
    batch: usize,
    prefix: usize,
}

static STATE: OnceLock<State> = OnceLock::new();
static REPORT: OnceLock<bool> = OnceLock::new();

/// # Safety
/// The same image and installation contract as the other heap hooks.
pub(super) unsafe fn install(hash: &str, base: usize) {
    if cfg!(feature = "diagnostics") || hash != IMAGE {
        return;
    }
    let report = match std::env::var("LARP_TRANSIENT_CLOSE_SUFFIX").as_deref() {
        Ok("1") | Err(_) => false,
        Ok("report") => true,
        _ => return,
    };
    // At this site both input registers are intact. Check the complete
    // close-and-release routine as well as the call target before patching.
    for (at, size, expected) in [
        (0x4da_a110, 0xa6, "16f24f8e4394d51e7ea8ee7ae68f6434830b30916080dca19f4486ceb527cf09"),
        (CLOSE, 0xb3, "a5c43734262e5ebb96eacef471cea2a4901477f217fca2e3f2739ff4475ac588"),
        (0x4da_9f80, 0x35, "0b5902ad2abf8ac9dca3ddb226418c8fbabb911326c0ae424bdfecb6660c7fb7"),
        (0x5_c280, 0xa8, "eec0adcebed81b0bc4157a2343bf3401fd676cb47449ca64c3b395dfbb606310"),
        (0x4d9_d9a0, 0x45, "0c4dd8fbacaf946a894389edb2e1b3da5745fc38aa63bce37e08a5f59e95a2f5"),
    ] {
        // SAFETY: these spans are executable text of the matched retail image.
        let code = unsafe { std::slice::from_raw_parts((base + at) as *const u8, size) };
        if blake3::hash(code).to_hex().as_str() != expected {
            tracing::warn!(at, "heap events: unexpected transient allocator code");
            return;
        }
    }
    // SAFETY: RCX is the command buffer and DL the keep flag. The caller
    // ignores RAX. The original target is called exactly once by close().
    match unsafe { larp_loader::call_site(base + SITE, &CALL, close as *const () as usize) } {
        Err(e) => tracing::warn!("heap events: transient close hook unavailable: {e}"),
        Ok(()) => {
            let _ = REPORT.set(report);
            tracing::info!(report, "heap events: observe final transient page cursors");
        }
    }
}

extern "system" fn close(cmdbuf: usize, keep: u8) {
    let &(ref t, image) = TABLE.get().expect("installed after heap events");
    // SAFETY: exact original site. The close calls the barrier flush, which
    // may allocate or switch pages, so sample only *after* the call.
    let original: extern "system" fn(usize) = unsafe { std::mem::transmute(image + CLOSE) };
    original(cmdbuf);
    if keep == 0 && heapfeed::on() && let Some(pool) = MARKS.pool(t, image) {
        // SAFETY: the current page still belongs to this closing context.
        unsafe { observe(t, cmdbuf, pool) };
    }
}

fn slot<'a>(state: &'a State, pool: &Pool, memory: usize) -> Option<std::sync::MutexGuard<'a, Page>> {
    pool.mark(memory)?;
    Some(state.pages.get((memory - pool.base) / pool.page)?.lock().ok()?)
}

/// # Safety
/// The post-close, pre-release state on this build.
unsafe fn observe(t: &HeapEvents, cmdbuf: usize, pool: &Pool) {
    let Some(&report) = REPORT.get() else { return };
    // SAFETY: fields of the current page and the context that owns it.
    let p = unsafe { page_state(t, cmdbuf) };
    if p.record == 0 || p.left < 4096 || p.left > pool.page
        || p.cursor.checked_sub(p.left) != Some(p.memory)
        || !heapfeed::staged_source(p.memory, pool.page)
    {
        return;
    }
    // SAFETY: 0x5c2e4 records the owner, 0x5c2fe increments the
    // generation. 0x4daa1a8 returns this batch to the enqueue caller.
    let (owner, refs, generation, batch) = unsafe {
        (load::<usize>(p.record + 0x40), load::<u32>(p.record + 0x20),
         load::<u32>(p.record + 0x24), load::<usize>(cmdbuf - 0x590))
    };
    if owner != cmdbuf - t.transient.context_cmdbuf_at || refs != 1 || batch == 0 {
        return;
    }
    let state = STATE.get_or_init(|| State {
        pages: (0..pool.marks.len()).map(|_| Mutex::<Page>::default()).collect(),
        report,
    });
    if let Some(mut page) = slot(state, pool, p.memory) {
        page.closed = Some(Closed { record: p.record, generation, batch, prefix: p.left & !4095 });
    }
}

pub(super) fn discard(pool: Option<&Pool>, memory: usize) {
    if let (Some(state), Some(pool)) = (STATE.get(), pool)
        && let Some(mut page) = slot(state, pool, memory)
    {
        page.closed = None;
        page.previous = None;
    }
}

/// # Safety
/// The page record is on the owned freed chain, before publication.
pub(super) unsafe fn prefix(pool: Option<&Pool>, record: usize, memory: usize, len: usize, batch: usize) -> usize {
    let (Some(state), Some(pool)) = (STATE.get(), pool) else { return 0 };
    let Some(mut page) = slot(state, pool, memory) else { return 0 };
    let closed = page.closed.take();
    let prev = page.previous.take();
    // Use only complete, staged graphics lifetimes. A kick, compute
    // release or discard breaks the chain, even if the address recurs.
    if batch == 0 || len != pool.page || !heapfeed::staged_source(memory, len) {
        return 0;
    }
    // SAFETY: standard page record at release per 0x4da9f80.
    let (generation, refs, owner) = unsafe {
        (load::<u32>(record + 0x24), load::<u32>(record + 0x20), load::<usize>(record + 0x40))
    };
    if refs != 0 || owner != 0 {
        return 0;
    }
    page.previous = Some((record, generation));
    let prefix = match (prev, closed) {
        (Some((last, n)), Some(c)) if last == record && n.checked_add(1) == Some(generation)
            && c.record == record && c.generation == generation && c.batch == batch
            && c.prefix <= len => c.prefix,
        _ => 0,
    };
    if state.report {
        audit(&mut page, memory, len, prefix);
        return 0;
    }
    if prefix != 0 {
        let _zone = larp_tracy::zone!("heap feed: final page suffix", "page={len} skip={prefix}");
    }
    prefix
}

// Report-only run. Compare every proposed omitted byte against the
// preceding release, never suppressing an upload in this mode.
fn audit(page: &mut Page, memory: usize, len: usize, prefix: usize) {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    thread_local! { static SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) }; }
    SCRATCH.with_borrow_mut(|tmp| {
        tmp.resize(len, 0);
        let mut n = 0;
        // SAFETY: the kernel checks this source in the current process.
        if unsafe { ReadProcessMemory(GetCurrentProcess(), memory as _, tmp.as_mut_ptr().cast(), len, &mut n) } == 0 || n != len {
            page.previous = None;
            tracing::warn!("heap events: could not read final transient page");
            return;
        }
        if prefix != 0 {
            let equal = page.snapshot.get(..prefix) == Some(&tmp[..prefix]);
            let _zone = larp_tracy::zone!("heap feed: audit final page suffix", "page={len} skip={prefix} equal={equal}");
            if !equal {
                static WARN: std::sync::Once = std::sync::Once::new();
                WARN.call_once(|| tracing::warn!("heap events: final transient page prefix changed"));
            }
        }
        std::mem::swap(&mut page.snapshot, tmp);
    });
}
