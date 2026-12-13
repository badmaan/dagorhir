//! Isolated decoded-result cache for pure-ZLIB DirectStorage file requests
//! (`LARP_DSTORAGE_CACHE_ZLIB=0` to disable).
//!
//! Stored in `<cache_dir>/dstorage-zlib` (`data.bin` + `index.bin`), completely
//! separate from `<cache_dir>/dstorage` (BCPACK store) so toggling or filling
//! this cache never evicts or invalidates BCPack entries.
//! `LARP_DSTORAGE_ZLIB_LZ4=1` uses a separate store for raw and LZ4 records.
//! `LARP_DSTORAGE_ZLIB_READ_ONLY=1` uses the validated prefix of an existing
//! store and decodes misses from the title's original data without adding them.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fs::OpenOptions;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::io::Write;
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{
    AtomicBool, AtomicU8, AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use std::time::Instant;

use super::store::FileId;
use super::{BCPACK, MEMORY_SOURCE, Request, ZLIB};

const MAGIC: &[u8; 16] = b"larp dszlib\0\0\0\0\0";
const RAW_FORMAT: u32 = 1;
const COMPACT_FORMAT: u32 = 2;
const HEADER: u64 = 20; // 16-byte magic + 4-byte format
const KEY: usize = 48;
/// Key (48) + offset (8) + path_len (4) + len (4) + data_crc (4) + own_crc (4) = 72 bytes.
const INDEX_RECORD: usize = KEY + 8 + 4 + 4 + 4 + 4;
const RECORD_MAGIC: u32 = u32::from_le_bytes(*b"LDSZ");
const RECORD_HEAD: usize = 4 + 4 + KEY;
/// In the separate compact store, the length word's top bit marks an LZ4 block.
/// The remaining bits count bytes on disk. The other fields retain their layout.
const COMPRESSED: u32 = 1 << 31;
const MIN_SAVED: usize = 4096;
const QUEUE_BYTES: u64 = 256 << 20;
/// The store's size limit (`LARP_DSTORAGE_ZLIB_CAP_GB`). At 8 a store an
/// earlier build filled past it (29 GB) took no write again: every miss was
/// inflated on every run.
const DEFAULT_CAP_GB: u64 = 64;
const DEFAULT_SCRATCH_RETAIN_MB: usize = 64;
const INDEX_CHUNK_RECORDS: usize = 910;

const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const FILE_FLAG_RANDOM_ACCESS: u32 = 0x1000_0000;

/// The decoded cache was written in streaming order. Allow the system's
/// normal read-ahead when comparing a repeat of that route.
fn reader_flags() -> u32 {
    static FLAGS: OnceLock<u32> = OnceLock::new();
    *FLAGS.get_or_init(|| {
        if std::env::var_os("LARP_DSTORAGE_ZLIB_READ_AHEAD").is_some_and(|v| v == "1") {
            0
        } else {
            FILE_FLAG_RANDOM_ACCESS
        }
    })
}
const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;
const SECTOR: usize = 4096;

const OFF: u8 = 0;
const LOADING: u8 = 1;
const READY: u8 = 2;
const FAILED: u8 = 3;

static STATE: AtomicU8 = AtomicU8::new(OFF);
static WRITING: AtomicBool = AtomicBool::new(true);
static PENDING: AtomicU64 = AtomicU64::new(0);

static HITS: AtomicU64 = AtomicU64::new(0);
static DIRECT_HITS: AtomicU64 = AtomicU64::new(0);
static MAPPED_HITS: AtomicU64 = AtomicU64::new(0);
static MAPPED_FAILED: AtomicU64 = AtomicU64::new(0);
static RESIDENT_HITS: AtomicU64 = AtomicU64::new(0);
static RESIDENT_BYTES: AtomicU64 = AtomicU64::new(0);
static HIT_BYTES: AtomicU64 = AtomicU64::new(0);
static HIT_DISK_BYTES: AtomicU64 = AtomicU64::new(0);
static MAX_HIT_BYTES: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);
static STORED: AtomicU64 = AtomicU64::new(0);
static STORED_BYTES: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);
static ENTRIES: AtomicU64 = AtomicU64::new(0);
static DATA_END: AtomicU64 = AtomicU64::new(0);
static WINDOW_HITS: AtomicU64 = AtomicU64::new(0);
static WINDOW_LOADS: AtomicU64 = AtomicU64::new(0);
static LAST_LOG_MS: AtomicU64 = AtomicU64::new(0);
static LAST_LOG_TOTAL: AtomicU64 = AtomicU64::new(0);

#[inline]
pub(crate) const fn fast_read_enabled() -> bool {
    true
}

fn compact_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_DSTORAGE_ZLIB_LZ4").is_some_and(|v| v == "1"))
}

fn compact_payload(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < MIN_SAVED * 2 || bytes.len() >= COMPRESSED as usize {
        return None;
    }
    let encoded = lz4_flex::block::compress_prepend_size(bytes);
    (encoded.len() + MIN_SAVED <= bytes.len()).then_some(encoded)
}

fn encoded_len(encoded: &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(*encoded.first_chunk::<4>()?) as usize)
}

fn expand_payload(encoded: &[u8], out: &mut [u8], expected_crc: u32) -> Result<usize, ()> {
    let (len, payload) = encoded.split_first_chunk::<4>().ok_or(())?;
    let len = u32::from_le_bytes(*len) as usize;
    let out = out.get_mut(..len).ok_or(())?;
    let n = lz4_flex::block::decompress_into(payload, out).map_err(|_| ())?;
    if n != len || zlib_rs::crc32::crc32(0, out) != expected_crc {
        return Err(());
    }
    Ok(n)
}

/// Store reads go through the system's file cache, so a stretch the title
/// streams again comes from memory; `LARP_DSTORAGE_ZLIB_BUFFERED=0` bypasses
/// it. Unbuffered, a hit took 1.2 to 1.4 ms against 0.36 ms to inflate the
/// game's own file, and streaming fell behind: 26% fewer objects drawn at
/// speed, late textures.
#[inline]
pub(crate) fn unbuffered_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_DSTORAGE_ZLIB_BUFFERED").is_some_and(|v| v == "0"))
}

#[inline]
const fn scratch_retain_cap() -> usize {
    DEFAULT_SCRATCH_RETAIN_MB << 20
}

fn cap_bytes() -> u64 {
    std::env::var("LARP_DSTORAGE_ZLIB_CAP_GB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(DEFAULT_CAP_GB) << 30
}

#[derive(Default)]
struct KeyHasher(u64);

impl Hasher for KeyHasher {
    #[inline]
    fn finish(&self) -> u64 {
        let mut h = self.0;
        h ^= h >> 33;
        h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
        h ^= h >> 33;
        h
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Key([u8; KEY]);

impl Hash for Key {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        for chunk in self.0.chunks_exact(8) {
            state.write_u64(u64::from_le_bytes(chunk.try_into().unwrap_or_default()));
        }
    }
}

impl Key {
    fn of(file: &FileId, request: &Request) -> Key {
        let mut key = [0u8; KEY];
        let decoding = request.options & (ZLIB | BCPACK);
        let intermediate = if decoding & ZLIB != 0 { request.intermediate_size } else { 0 };
        let words = [file.path_hash, file.size, file.time, request.offset];
        for (i, w) in words.iter().enumerate() {
            key[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
        }
        let small = [request.source_size, intermediate, request.destination_size, decoding as u32];
        for (i, w) in small.iter().enumerate() {
            key[32 + i * 4..36 + i * 4].copy_from_slice(&w.to_le_bytes());
        }
        Key(key)
    }

    fn destination_len(self) -> usize {
        u32::from_le_bytes(self.0[40..44].try_into().unwrap()) as usize
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Loc {
    offset: u64,
    path_len: u32,
    len: u32,
    crc: u32,
    // One-based slot in the immutable decoded table, zero for bypass.
    // Fits in the existing padding, absent from the on-disk format.
    indexed: u32,
}

impl Loc {
    fn compressed(self) -> bool {
        self.len & COMPRESSED != 0
    }

    fn disk_len(self) -> usize {
        (self.len & !COMPRESSED) as usize
    }

    fn record_len(&self) -> u64 {
        RECORD_HEAD as u64 + u64::from(self.path_len) + self.disk_len() as u64
    }

    #[inline]
    fn payload_offset(&self) -> u64 {
        self.offset + RECORD_HEAD as u64 + u64::from(self.path_len)
    }
}

type IndexMap = HashMap<Key, Loc, BuildHasherDefault<KeyHasher>>;

struct Entry {
    key: Key,
    path: Box<str>,
    bytes: Kept,
}

struct Store {
    data: PathBuf,
    cap: u64,
    index: RwLock<IndexMap>,
    /// Published once before READY when the cache was explicitly opened read-only.
    readonly_index: OnceLock<IndexMap>,
    queue: Mutex<VecDeque<Entry>>,
    wake: Condvar,
}

impl Store {
    #[inline]
    fn with_index<T>(&self, read: impl FnOnce(&IndexMap) -> T) -> T {
        if let Some(index) = self.readonly_index.get() {
            return read(index);
        }
        read(&self.index.read().unwrap_or_else(|e| e.into_inner()))
    }

    #[inline]
    fn lookup(&self, key: &Key) -> Option<Loc> {
        self.with_index(|index| index.get(key).copied())
    }
}

static STORE: OnceLock<Store> = OnceLock::new();
/// `data.bin` as it was at the open, mapped: hits inside it are copied
/// from there (`super::mapped`).
static VIEW: OnceLock<super::mapped::View> = OnceLock::new();

struct ResidentRange {
    start: u64,
    bytes: Box<[u8]>,
}

impl ResidentRange {
    fn at(&self, offset: u64, len: usize) -> Option<&[u8]> {
        let start = usize::try_from(offset.checked_sub(self.start)?).ok()?;
        self.bytes.get(start..start.checked_add(len)?)
    }
}

static RESIDENT: OnceLock<Vec<ResidentRange>> = OnceLock::new();
struct ResidentLoad {
    post_prewarm: bool,
    pending: Option<(std::fs::File, u64)>,
}

static RESIDENT_LOAD: Mutex<ResidentLoad> = Mutex::new(ResidentLoad { post_prewarm: false, pending: None });
static LOAD_RESIDENT_ONCE: std::sync::Once = std::sync::Once::new();

pub(super) fn load_resident_after_prewarm_enabled() -> bool {
    std::env::var_os("LARP_DSTORAGE_ZLIB_RESIDENT_RANGE_MB").is_some()
        && std::env::var_os("LARP_DSTORAGE_ZLIB_RESIDENT_AFTER_PREWARM").is_some_and(|value| value == "1")
        && !std::env::var_os("LARP_SKIP_STARTUP_WAIT").is_some_and(|value| value == "1")
}

/// Parse a comma-separated list of offset:length pairs in MiB. Merge
/// adjacent ranges so a read across their shared boundary stays resident.
fn resident_ranges(value: &str, validated_end: u64) -> Option<Vec<(u64, u64)>> {
    let mut spans = Vec::new();
    for pair in value.split(',') {
        let (start, len) = pair.trim().split_once(':')?;
        let start = start.parse::<u64>().ok()?.checked_mul(1 << 20)?;
        let len = len.parse::<u64>().ok()?.checked_mul(1 << 20)?;
        let end = start.checked_add(len)?;
        if len == 0 || end > validated_end {
            return None;
        }
        spans.push((start, end));
    }
    spans.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(spans.len());
    for (start, end) in spans {
        if let Some((_, last_end)) = merged.last_mut()
            && start <= *last_end
        {
            *last_end = (*last_end).max(end);
        } else {
            merged.push((start, end));
        }
    }
    let total = merged.iter().map(|(start, end)| end - start).sum::<u64>();
    (total <= 8 << 30).then_some(merged)
}

fn resident_bytes(offset: u64, len: usize) -> Option<&'static [u8]> {
    let ranges = RESIDENT.get()?;
    let next = ranges.partition_point(|range| range.start <= offset);
    ranges.get(next.checked_sub(1)?)?.at(offset, len)
}

fn borrow_resident() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("LARP_DSTORAGE_ZLIB_BORROW_RESIDENT").is_some_and(|value| value == "1"))
}

fn count_resident_hit(len: usize) {
    RESIDENT_HITS.fetch_add(1, Relaxed);
    RESIDENT_BYTES.fetch_add(len as u64, Relaxed);
}

/// Keep measured regions of the read-only store in process memory.
fn load_resident_data(file: &std::fs::File, validated_end: u64) {
    let Ok(value) = std::env::var("LARP_DSTORAGE_ZLIB_RESIDENT_RANGE_MB") else {
        return;
    };
    let Some(spans) = resident_ranges(&value, validated_end) else {
        return;
    };
    let _zone = larp_tracy::zone!("dstorage: load decoded cache ranges into memory");
    let mut loaded = Vec::with_capacity(spans.len());
    for (start, end) in spans {
        let len = (end - start) as usize;
        match super::store::load_resident_range(file, start, len) {
            Ok(bytes) => loaded.push(ResidentRange { start, bytes }),
            Err(error) => {
                tracing::warn!(%error, start, bytes = len, "dstorage-zlib: resident range unavailable");
                return;
            }
        }
    }
    let bytes = loaded.iter().map(|range| range.bytes.len()).sum::<usize>();
    tracing::info!(ranges = loaded.len(), bytes, "dstorage-zlib: resident ranges ready");
    let _ = RESIDENT.set(loaded);
}

pub(super) fn load_after_prewarm() {
    let pending = {
        let mut load = RESIDENT_LOAD.lock().unwrap_or_else(|error| error.into_inner());
        load.post_prewarm = true;
        load.pending.take()
    };
    if let Some((file, end)) = pending {
        LOAD_RESIDENT_ONCE.call_once(|| load_resident_data(&file, end));
    }
}

fn start_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn maybe_log_summary() {
    let now = start_ms();
    let prev_ms = LAST_LOG_MS.load(Relaxed);
    if now.saturating_sub(prev_ms) < 5_000 {
        return;
    }
    let hits = HITS.load(Relaxed);
    let misses = MISSES.load(Relaxed);
    let total = hits.saturating_add(misses);
    if total == 0 || total == LAST_LOG_TOTAL.load(Relaxed) {
        return;
    }
    if LAST_LOG_MS.compare_exchange(prev_ms, now, Relaxed, Relaxed).is_ok() {
        LAST_LOG_TOTAL.store(total, Relaxed);
        tracing::info!(
            hits,
            direct_hits = DIRECT_HITS.load(Relaxed),
            mapped_hits = MAPPED_HITS.load(Relaxed),
            mapped_failed = MAPPED_FAILED.load(Relaxed),
            resident_hits = RESIDENT_HITS.load(Relaxed),
            resident_mb = RESIDENT_BYTES.load(Relaxed) >> 20,
            window_hits = WINDOW_HITS.load(Relaxed),
            window_loads = WINDOW_LOADS.load(Relaxed),
            hit_mb = HIT_BYTES.load(Relaxed) >> 20,
            hit_disk_mb = HIT_DISK_BYTES.load(Relaxed).saturating_sub(RESIDENT_BYTES.load(Relaxed)) >> 20,
            max_hit_kb = MAX_HIT_BYTES.load(Relaxed) >> 10,
            misses,
            stored = STORED.load(Relaxed),
            stored_mb = STORED_BYTES.load(Relaxed) >> 20,
            dropped = DROPPED.load(Relaxed),
            entries = ENTRIES.load(Relaxed),
            data_mb = DATA_END.load(Relaxed) >> 20,
            "dstorage-zlib: summary"
        );
    }
}

#[inline]
fn sector_align_range(offset: u64, len: usize) -> (u64, usize, usize) {
    let mask = SECTOR as u64 - 1;
    let aligned_off = offset & !mask;
    let lead = (offset - aligned_off) as usize;
    let end_needed = lead.saturating_add(len);
    let aligned_len = (end_needed.saturating_add(SECTOR - 1)) & !(SECTOR - 1);
    (aligned_off, lead, aligned_len)
}

fn read_unbuffered_at(
    file: &std::fs::File,
    buf: &mut [u8],
    aligned_off: u64,
    min_bytes: usize,
) -> std::io::Result<usize> {
    let mut done = 0usize;
    while done < min_bytes {
        let remaining = &mut buf[done..];
        match file.seek_read(remaining, aligned_off + done as u64)? {
            0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            n => {
                done += n;
                if done < min_bytes && (n & (SECTOR - 1)) != 0 {
                    return Err(std::io::ErrorKind::UnexpectedEof.into());
                }
            }
        }
    }
    Ok(done)
}

fn read_all_at(file: &std::fs::File, mut out: &mut [u8], mut at: u64) -> std::io::Result<()> {
    while !out.is_empty() {
        match file.seek_read(out, at)? {
            0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            n => {
                out = &mut out[n..];
                at += n as u64;
            }
        }
    }
    Ok(())
}

fn header_bytes() -> [u8; HEADER as usize] {
    let mut h = [0u8; HEADER as usize];
    h[..16].copy_from_slice(MAGIC);
    let format = if compact_enabled() { COMPACT_FORMAT } else { RAW_FORMAT };
    h[16..20].copy_from_slice(&format.to_le_bytes());
    h
}


fn open_store_file(path: &Path, readonly: bool) -> std::io::Result<(std::fs::File, u64, bool)> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(!readonly)
        .create(!readonly)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(path)?;
    let expected = header_bytes();
    let len = file.metadata()?.len();
    if len >= HEADER {
        let mut got = [0u8; HEADER as usize];
        if read_all_at(&file, &mut got, 0).is_ok() && got == expected {
            return Ok((file, len, false));
        }
    }
    if readonly {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid decoded cache header"));
    }
    file.set_len(0)?;
    file.seek_write(&expected, 0)?;
    file.flush()?;
    Ok((file, HEADER, true))
}

fn load_index(
    index_file: &std::fs::File,
    index_len: u64,
    data_len: u64,
) -> (IndexMap, u64, u64) {
    let mut map = IndexMap::default();
    let mut valid_data_end = HEADER;
    let mut valid_index_end = HEADER;
    let total_records = index_len.saturating_sub(HEADER) / INDEX_RECORD as u64;
    map.reserve(total_records as usize);
    let mut buf = vec![0u8; INDEX_CHUNK_RECORDS * INDEX_RECORD];
    let mut pos = HEADER;
    while pos + INDEX_RECORD as u64 <= index_len {
        let avail = (index_len - pos) as usize;
        let to_read = (avail / INDEX_RECORD).min(INDEX_CHUNK_RECORDS) * INDEX_RECORD;
        if to_read == 0 {
            break;
        }
        if read_all_at(index_file, &mut buf[..to_read], pos).is_err() {
            break;
        }
        let mut chunk_pos = pos;
        for rec in buf[..to_read].chunks_exact(INDEX_RECORD) {
            let own_crc = u32::from_le_bytes(rec[INDEX_RECORD - 4..].try_into().unwrap_or_default());
            if zlib_rs::crc32::crc32(0, &rec[..INDEX_RECORD - 4]) != own_crc {
                break;
            }
            let mut key = [0u8; KEY];
            key.copy_from_slice(&rec[..KEY]);
            let offset = u64::from_le_bytes(rec[KEY..KEY + 8].try_into().unwrap_or_default());
            let path_len = u32::from_le_bytes(rec[KEY + 8..KEY + 12].try_into().unwrap_or_default());
            let len = u32::from_le_bytes(rec[KEY + 12..KEY + 16].try_into().unwrap_or_default());
            let crc = u32::from_le_bytes(rec[KEY + 16..KEY + 20].try_into().unwrap_or_default());
            let key = Key(key);
            let loc = Loc { offset, path_len, len, crc, indexed: 0 };
            let rec_end = offset.saturating_add(loc.record_len());
            if offset < HEADER || rec_end > data_len || loc.disk_len() > key.destination_len()
                || (loc.compressed() && !compact_enabled())
            {
                break;
            }
            map.insert(key, loc);
            valid_data_end = valid_data_end.max(rec_end);
            chunk_pos += INDEX_RECORD as u64;
            valid_index_end = chunk_pos;
        }
        if chunk_pos < pos + to_read as u64 {
            break;
        }
        pos = chunk_pos;
    }
    (map, valid_data_end, valid_index_end)
}

/// Opens the sibling `dstorage-zlib` store beside `bcpack_dir` when
/// space permits. Existing caches can still be read on a nearly full drive.
pub(crate) fn open(bcpack_dir: &Path) {
    let mode = std::env::var("LARP_DSTORAGE_CACHE_ZLIB").ok();
    if mode.as_ref().is_some_and(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes")) {
        return;
    }
    if STATE.compare_exchange(OFF, LOADING, AcqRelOrRelease(), Relaxed).is_err() {
        return;
    }
    let compact = compact_enabled();
    let folder = if compact { "dstorage-zlib-lz4" } else { "dstorage-zlib" };
    let dir = bcpack_dir.parent().unwrap_or(bcpack_dir).join(folder);
    let mut cap = cap_bytes();
    if mode.is_none() {
        // Reserve space for saves, other caches and the system drive.
        let free = crate::modules::storage::disk_free(bcpack_dir);
        let used = dir.join("data.bin").metadata().map_or(0, |m| m.len());
        let room = if free == u64::MAX { 0 } else { free.saturating_sub(16 << 30) };
        cap = cap.min(used.saturating_add(room));
        if cap == 0 {
            STATE.store(FAILED, Release);
            return;
        }
    }
    let _ = STORE.set(Store {
        data: dir.join("data.bin"),
        cap,
        index: RwLock::new(IndexMap::default()),
        readonly_index: OnceLock::new(),
        queue: Mutex::new(VecDeque::new()),
        wake: Condvar::new(),
    });
    let readonly = std::env::var_os("LARP_DSTORAGE_ZLIB_READ_ONLY").is_some_and(|v| v == "1");
    let spawned = std::thread::Builder::new()
        .name("dstorage-zlib".into())
        .spawn(move || writer_thread(dir, cap, readonly));
    if let Err(error) = spawned {
        tracing::warn!(%error, "dstorage-zlib: failed to spawn writer thread");
        STATE.store(FAILED, Release);
    }
}

#[inline]
const fn AcqRelOrRelease() -> std::sync::atomic::Ordering {
    std::sync::atomic::Ordering::AcqRel
}

fn writer_thread(dir: PathBuf, cap: u64, readonly: bool) {
    if !readonly && let Err(error) = std::fs::create_dir_all(&dir) {
        tracing::warn!(%error, dir = %dir.display(), "dstorage-zlib: create_dir_all failed");
        STATE.store(FAILED, Release);
        return;
    }
    let (data_file, data_len, data_reset) = match open_store_file(&dir.join("data.bin"), readonly) {
        Ok(v) => v,
        Err(error) => {
            tracing::warn!(%error, readonly, "dstorage-zlib: open data.bin failed");
            STATE.store(FAILED, Release);
            return;
        }
    };
    let (index_file, index_len, index_reset) = match open_store_file(&dir.join("index.bin"), readonly) {
        Ok(v) => v,
        Err(error) => {
            tracing::warn!(%error, readonly, "dstorage-zlib: open index.bin failed");
            STATE.store(FAILED, Release);
            return;
        }
    };
    let (mut data_end, mut index_end) = if data_reset || index_reset {
        let _ = data_file.set_len(HEADER);
        let _ = index_file.set_len(HEADER);
        (HEADER, HEADER)
    } else {
        // Keep both files read-only across index validation and all
        // later borrows. A present writer rules out this mode only.
        static PIN: OnceLock<(std::fs::File, std::fs::File)> = OnceLock::new();
        let indexed = readonly && !unbuffered_enabled()
            && std::env::var_os("LARP_DSTORAGE_ZLIB_REPEAT_PAYLOAD").is_some_and(|mode| mode == "indexed")
            && {
                let pin = |name: &str| OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(dir.join(name));
                match (pin("data.bin"), pin("index.bin")) {
                    (Ok(data), Ok(index)) => PIN.set((data, index)).is_ok(),
                    _ => {
                        tracing::warn!("dstorage-zlib: could not hold both cache files read-only, using normal reads");
                        false
                    }
                }
            };
        let (mut map, d_end, i_end) = load_index(&index_file, index_len, data_len);
        if indexed {
            let table = IndexedPayloads::new(&mut map);
            tracing::info!(slots = table.slots.len(), "dstorage-zlib: reuse exact decoded records on demand");
            let _ = INDEXED.set(table);
        }
        if !readonly && d_end < data_len {
            let _ = data_file.set_len(d_end);
        }
        if !readonly && i_end < index_len {
            let _ = index_file.set_len(i_end);
        }
        let entries = map.len() as u64;
        if let Some(store) = STORE.get() {
            if readonly && std::env::var_os("LARP_DSTORAGE_ZLIB_IMMUTABLE_INDEX").is_some_and(|v| v == "1") {
                let _ = store.readonly_index.set(map);
            } else {
                *store.index.write().unwrap_or_else(|e| e.into_inner()) = map;
            }
        }
        ENTRIES.store(entries, Relaxed);
        (d_end, i_end)
    };
    DATA_END.store(data_end, Relaxed);
    if readonly || data_end >= cap {
        WRITING.store(false, Release);
    }
    if readonly && !unbuffered_enabled()
        && let Some(windows) = ReadWindows::configured(data_end)
    {
        tracing::info!(bytes = windows.size, admit_after = windows.admit_after, "dstorage-zlib: cache small buffered reads");
        let _ = READ_WINDOWS.set(windows);
    }
    if readonly && !unbuffered_enabled()
        && let Some(mode) = std::env::var_os("LARP_DSTORAGE_ZLIB_REPEAT_PAYLOAD")
    {
        if mode == "adaptive" {
            let _ = REPEAT_PAYLOADS.set(RepeatPayloads::adaptive(data_end));
            tracing::info!("dstorage-zlib: retain and replace repeated decoded payloads within a 256 MiB limit");
        } else if mode == "1" {
            let _ = REPEAT_PAYLOADS.set(RepeatPayloads::new(data_end));
            tracing::info!("dstorage-zlib: retain repeated mip payloads within a 32 MiB limit");
        }
    }
    if super::mapped::enabled() && !unbuffered_enabled() {
        if let Some(view) = super::mapped::View::map(&dir.join("data.bin")) {
            let _ = VIEW.set(view);
        }
    }
    if readonly {
        let deferred = if load_resident_after_prewarm_enabled() {
            let mut load = RESIDENT_LOAD.lock().unwrap_or_else(|error| error.into_inner());
            if !load.post_prewarm && let Ok(file) = data_file.try_clone() {
                load.pending = Some((file, data_end));
                tracing::info!("dstorage-zlib: deferring resident ranges until after the startup trim");
                true
            } else {
                false
            }
        } else {
            false
        };
        if !deferred {
            LOAD_RESIDENT_ONCE.call_once(|| load_resident_data(&data_file, data_end));
        }
    }
    STATE.store(READY, Release);
    tracing::info!(
        enabled = true,
        compact = compact_enabled(),
        readonly,
        fast_read = fast_read_enabled(),
        unbuffered = unbuffered_enabled(),
        mapped = VIEW.get().is_some(),
        dir = %dir.display(),
        entries = ENTRIES.load(Relaxed),
        data_mb = data_end >> 20,
        cap_gb = cap >> 30,
        "dstorage-zlib: ready"
    );
    if readonly {
        return;
    }

    let Some(store) = STORE.get() else {
        return;
    };
    let mut rec_buf: Vec<u8> = Vec::with_capacity(64 << 10);
    loop {
        let entry = {
            let mut q = store.queue.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(e) = q.pop_front() {
                    break e;
                }
                q = store.wake.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        if !WRITING.load(Acquire) {
            continue;
        }
        if store.index.read().unwrap_or_else(|e| e.into_inner()).contains_key(&entry.key) {
            continue;
        }
        let path_bytes = entry.path.as_bytes();
        let plain = &entry.bytes.0;
        let encoded = if compact_enabled() { compact_payload(plain) } else { None };
        let payload = encoded.as_deref().unwrap_or(plain);
        let Ok(path_len) = u32::try_from(path_bytes.len()) else { continue };
        let Ok(len) = u32::try_from(payload.len()) else { continue };
        let len_word = len | if encoded.is_some() { COMPRESSED } else { 0 };
        let rec_len = RECORD_HEAD as u64 + u64::from(path_len) + u64::from(len);
        if data_end.saturating_add(rec_len) > store.cap {
            WRITING.store(false, Release);
            let mut q = store.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.clear();
            tracing::info!(data_mb = data_end >> 20, cap_gb = store.cap >> 30, "dstorage-zlib: cap reached");
            continue;
        }

        let crc = zlib_rs::crc32::crc32(0, plain);
        rec_buf.clear();
        rec_buf.reserve(RECORD_HEAD + path_bytes.len());
        rec_buf.extend_from_slice(&RECORD_MAGIC.to_le_bytes());
        rec_buf.extend_from_slice(&path_len.to_le_bytes());
        rec_buf.extend_from_slice(&entry.key.0);
        rec_buf.extend_from_slice(path_bytes);

        let write_ok = (|| -> std::io::Result<()> {
            let mut off = data_end;
            let mut rem = &rec_buf[..];
            while !rem.is_empty() {
                let n = data_file.seek_write(rem, off)?;
                rem = &rem[n..];
                off += n as u64;
            }
            let mut pay = &payload[..];
            while !pay.is_empty() {
                let n = data_file.seek_write(pay, off)?;
                pay = &pay[n..];
                off += n as u64;
            }
            let mut idx = [0u8; INDEX_RECORD];
            idx[..KEY].copy_from_slice(&entry.key.0);
            idx[KEY..KEY + 8].copy_from_slice(&data_end.to_le_bytes());
            idx[KEY + 8..KEY + 12].copy_from_slice(&path_len.to_le_bytes());
            idx[KEY + 12..KEY + 16].copy_from_slice(&len_word.to_le_bytes());
            idx[KEY + 16..KEY + 20].copy_from_slice(&crc.to_le_bytes());
            let own_crc = zlib_rs::crc32::crc32(0, &idx[..INDEX_RECORD - 4]);
            idx[INDEX_RECORD - 4..].copy_from_slice(&own_crc.to_le_bytes());
            let mut ioff = index_end;
            let mut irem = &idx[..];
            while !irem.is_empty() {
                let n = index_file.seek_write(irem, ioff)?;
                irem = &irem[n..];
                ioff += n as u64;
            }
            Ok(())
        })();
        if let Err(error) = write_ok {
            tracing::warn!(%error, "dstorage-zlib: write failed; stopping further stores");
            WRITING.store(false, Release);
            store.queue.lock().unwrap_or_else(|e| e.into_inner()).clear();
            continue;
        }
        let loc = Loc {
            offset: data_end,
            path_len,
            len: len_word,
            crc,
            indexed: 0,
        };
        data_end += rec_len;
        index_end += INDEX_RECORD as u64;
        DATA_END.store(data_end, Relaxed);
        STORED.fetch_add(1, Relaxed);
        STORED_BYTES.fetch_add(u64::from(len), Relaxed);
        let mut map = store.index.write().unwrap_or_else(|e| e.into_inner());
        if map.insert(entry.key, loc).is_none() {
            ENTRIES.fetch_add(1, Relaxed);
        }
    }
}

pub(crate) struct Wanted<'a> {
    key: Key,
    file: &'a FileId,
}

/// Whether a submitted batch's hits are asked in ahead of their reads
/// (`LARP_DSTORAGE_PREFETCH=1`): the keys of the batch's requests go to a
/// thread of their own, which asks the system for the view's pages of every
/// hit among them in one call, so that the pages not in memory come from
/// the disk in parallel, not as each worker reaches its request.
fn batch_prefetch_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_DSTORAGE_PREFETCH").is_some_and(|v| v == "1"))
}

pub(crate) fn enqueue_prefetch_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    batch_prefetch_enabled()
        && *ON.get_or_init(|| std::env::var_os("LARP_DSTORAGE_PREFETCH_ENQUEUE").is_some_and(|v| v == "1"))
}

/// Only this owned key leaves the title thread. Speculation cannot access
/// the request's destination or affect the status assigned at Submit.
pub(crate) fn prefetch_key(request: &Request) -> Option<Key> {
    if VIEW.get().is_none()
        || STATE.load(Acquire) != READY
        || request.options != ZLIB
        || request.source.is_null()
    {
        return None;
    }
    wanted(request, super::file_id(request)).map(|want| want.key)
}

/// Keys of a batch's requests, for [`prefetch_batch`]; none where the store is not mapped.
pub(crate) fn batch_keys<'a>(requests: impl Iterator<Item = &'a Request>) -> Vec<Key> {
    if !batch_prefetch_enabled() || VIEW.get().is_none() || STATE.load(Acquire) != READY {
        return Vec::new();
    }
    requests.filter_map(prefetch_key).collect()
}

/// Sends a batch's keys ([`batch_keys`]) to the prefetching thread.
pub(crate) fn prefetch_batch(keys: Vec<Key>) {
    use std::sync::mpsc::{SyncSender, sync_channel};
    const BATCHES: usize = 16;
    const MAX_RANGES: usize = 64;
    const MAX_BYTES: usize = 4 << 20;
    static PREFETCH: OnceLock<Option<SyncSender<Vec<Key>>>> = OnceLock::new();
    if keys.is_empty() {
        return;
    }
    let Some(prefetch) = PREFETCH.get_or_init(|| {
        let (send, recv) = sync_channel::<Vec<Key>>(BATCHES);
        let limited = std::env::var_os("LARP_DSTORAGE_PREFETCH_LIMIT_BATCH").is_some_and(|v| v == "1");
        std::thread::Builder::new()
            .name("dstorage prefetch".into())
            .spawn(move || {
                larp_tracy::thread_name("dstorage prefetch");
                let mut ranges = Vec::new();
                while let Ok(first) = recv.recv() {
                    let batches = std::iter::once(first).chain(recv.try_iter().take(BATCHES - 1));
                    let (Some(view), Some(store)) = (VIEW.get(), STORE.get()) else { continue };
                    ranges.clear();
                    let mut bytes = 0;
                    store.with_index(|index| {
                        for key in batches.flatten() {
                            if limited && (ranges.len() == MAX_RANGES || bytes == MAX_BYTES) {
                                break;
                            }
                            if let Some(loc) = index.get(&key)
                                && !loc.compressed()
                                && let Some(at) = view.at(loc.payload_offset(), loc.disk_len())
                            {
                                let len = loc.disk_len();
                                if limited && len > MAX_BYTES - bytes {
                                    continue;
                                }
                                ranges.push((at as usize, len));
                                bytes += len;
                            }
                        }
                    });
                    let _zone = larp_tracy::zone!("dstorage: prefetch decoded cache", "ranges={} bytes={bytes}", ranges.len());
                    super::mapped::prefetch_ranges(&mut ranges);
                }
            })
            .ok()
            .map(|_| send)
    }) else {
        return;
    };
    // A slow prefetch must never stall submission or grow the queue.
    let _ = prefetch.try_send(keys);
}

pub(crate) fn wanted<'a>(request: &Request, file: Option<&'a FileId>) -> Option<Wanted<'a>> {

    if request.options & BCPACK != 0 || request.options & ZLIB == 0 {
        return None;
    }
    match STATE.load(Acquire) {
        LOADING | READY => {}
        _ => return None,
    }
    if request.options & MEMORY_SOURCE != 0 {
        return None;
    }
    let file = file?;
    Some(Wanted {
        key: Key::of(file, request),
        file,
    })
}

struct AlignedBuf {
    ptr: *mut u8,
    cap: usize,
}

impl AlignedBuf {
    const fn new() -> Self {
        Self {
            ptr: std::ptr::null_mut(),
            cap: 0,
        }
    }

    fn ensure(&mut self, needed: usize) -> Option<&mut [u8]> {
        if needed == 0 {
            return Some(&mut []);
        }
        let rounded = needed.checked_add(SECTOR - 1)? & !(SECTOR - 1);
        if self.cap < rounded {
            self.free();
            let layout = std::alloc::Layout::from_size_align(rounded, SECTOR).ok()?;
            // SAFETY: non-zero `rounded` multiple of `SECTOR`, valid layout.
            let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
            if ptr.is_null() {
                return None;
            }
            self.ptr = ptr;
            self.cap = rounded;
        }
        // SAFETY: `self.ptr` is valid, 4096-aligned, and initialized for `self.cap >= rounded` bytes.
        Some(unsafe { std::slice::from_raw_parts_mut(self.ptr, rounded) })
    }


    fn trim_oversized(&mut self) {
        if self.cap > scratch_retain_cap() {
            self.free();
        }
    }

    fn free(&mut self) {
        if !self.ptr.is_null() && self.cap > 0 {
            if let Ok(layout) = std::alloc::Layout::from_size_align(self.cap, SECTOR) {
                // SAFETY: matches allocation layout from `ensure()`.
                unsafe { std::alloc::dealloc(self.ptr, layout) };
            }
        }
        self.ptr = std::ptr::null_mut();
        self.cap = 0;
    }
}

impl Drop for AlignedBuf {
    fn drop(&mut self) {
        self.free();
    }
}

// Small, frequently requested records account for most file calls.
// Avoid direct-map collisions and never fill adjacent, unrequested data.
// Each retained byte belongs to one validated key in this process's
// read-only index. No eviction means a title write can borrow the bytes
// without a lock or a second copy through the reader's scratch buffer.
const INDEXED_BUDGET: u64 = 512 << 20;
static INDEXED: OnceLock<IndexedPayloads> = OnceLock::new();

#[derive(Default)]
struct IndexedSlot {
    reads: AtomicU8,
    bytes: OnceLock<Box<[u8]>>,
}

struct IndexedPayloads {
    slots: Box<[IndexedSlot]>,
    retained: AtomicU64,
}

impl IndexedPayloads {
    fn new(index: &mut IndexMap) -> Self {
        let mut count = 0u32;
        for loc in index.values_mut() {
            if count < u32::MAX && !loc.compressed() && (1..=(64 << 10)).contains(&loc.len) {
                count += 1;
                loc.indexed = count;
            }
        }
        let slots = (0..count).map(|_| IndexedSlot::default()).collect();
        Self { slots, retained: AtomicU64::new(0) }
    }

    fn get(&self, loc: Loc, len: usize) -> Option<&[u8]> {
        let slot = self.slots.get(loc.indexed.checked_sub(1)? as usize)?;
        let bytes = slot.bytes.get()?.get(..len)?;
        let _zone = larp_tracy::zone!("dstorage: reuse indexed payload", "{} B", bytes.len());
        count_resident_hit(bytes.len());
        Some(bytes)
    }

    fn remember(&self, loc: Loc, bytes: &[u8]) {
        let Some(i) = loc.indexed.checked_sub(1) else { return };
        let slot = &self.slots[i as usize];
        if bytes.len() != loc.disk_len() || self.retained.load(Relaxed) >= INDEXED_BUDGET {
            return;
        }
        // Cheap small reads fit early. Require more evidence of reuse
        // before committing space for a larger payload. Only one reader
        // can win admission, even for simultaneous identical requests.
        let admit = if bytes.len() <= 8192 { 1 } else if bytes.len() <= 32768 { 3 } else { 5 };
        let prev = slot.reads.fetch_update(Relaxed, Relaxed, |n| (n < admit).then_some(n + 1));
        if prev != Ok(admit - 1) {
            return;
        }
        let _zone = larp_tracy::zone!("dstorage: retain indexed payload");
        if zlib_rs::crc32::crc32(0, bytes) != loc.crc {
            return;
        }
        if self.retained.fetch_update(Relaxed, Relaxed, |used| {
            let next = used + bytes.len() as u64;
            (next <= INDEXED_BUDGET).then_some(next)
        }).is_ok() {
            let _ = slot.bytes.set(Box::from(bytes));
        }
    }
}

/// Records seen twice are eligible for caching. Cold records do not copy
/// any bytes into this cache and never cause another file read.
#[derive(Default)]
struct RepeatPayload {
    candidate: Option<(u64, usize)>,
    cached: Option<(u64, Box<[u8]>)>,
}

const REPEAT_PAYLOAD_SLOTS: usize = 256;
const REPEAT_PAYLOAD_MAX: usize = 128 << 10;
const ADAPTIVE_PAYLOAD_SLOTS: usize = 8192;
const ADAPTIVE_PAYLOAD_MAX: usize = 256 << 10;
const ADAPTIVE_PAYLOAD_BUDGET: u64 = 256 << 20;

struct RepeatPayloads {
    end: u64,
    max_payload: usize,
    replace: bool,
    retained: AtomicU64,
    slots: Box<[Mutex<RepeatPayload>]>,
}

static REPEAT_PAYLOADS: OnceLock<RepeatPayloads> = OnceLock::new();

impl RepeatPayloads {
    fn new(end: u64) -> Self {
        Self::with_capacity(end, REPEAT_PAYLOAD_SLOTS, REPEAT_PAYLOAD_MAX, false)
    }

    fn adaptive(end: u64) -> Self {
        Self::with_capacity(end, ADAPTIVE_PAYLOAD_SLOTS, ADAPTIVE_PAYLOAD_MAX, true)
    }

    fn with_capacity(end: u64, count: usize, max_payload: usize, replace: bool) -> Self {
        let slots = (0..count).map(|_| Mutex::new(RepeatPayload::default())).collect();
        Self { end, max_payload, replace, retained: AtomicU64::new(0), slots }
    }

    fn read(&self, offset: u64, out: &mut [u8], read: impl FnOnce(&mut [u8]) -> bool) -> bool {
        if out.is_empty() || out.len() > self.max_payload
            || offset.checked_add(out.len() as u64).is_none_or(|end| end > self.end)
        {
            return read(out);
        }
        let key = (offset, out.len());
        let hash = (offset ^ (offset >> 17)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let slot = &self.slots[(hash >> (64 - self.slots.len().ilog2())) as usize];
        let cache_after_read = if let Ok(mut cached) = slot.try_lock() {
            if let Some((at, bytes)) = &cached.cached
                && (*at, bytes.len()) == key
            {
                let _zone = larp_tracy::zone!("dstorage: reuse decoded mip payload");
                out.copy_from_slice(bytes);
                return true;
            }
            if cached.candidate == Some(key) {
                true
            } else {
                if self.replace || cached.cached.is_none() {
                    cached.candidate = Some(key);
                }
                false
            }
        } else {
            false
        };
        if !read(out) {
            return false;
        }
        if cache_after_read
            && let Ok(mut cached) = slot.try_lock()
            && cached.candidate == Some(key)
        {
            let old_len = cached.cached.as_ref().map_or(0, |(_, bytes)| bytes.len() as u64);
            let new_len = out.len() as u64;
            let growth = new_len.saturating_sub(old_len);
            if !self.replace || growth == 0 || self.retained.fetch_update(Relaxed, Relaxed, |used| {
                (used + growth <= ADAPTIVE_PAYLOAD_BUDGET).then_some(used + growth)
            }).is_ok() {
                let _zone = larp_tracy::zone!("dstorage: retain decoded mip payload");
                drop(cached.cached.take());
                if self.replace && old_len > new_len {
                    self.retained.fetch_sub(old_len - new_len, Relaxed);
                }
                cached.cached = Some((offset, Box::from(&*out)));
                cached.candidate = None;
            }
        }
        true
    }
}

struct Reader {
    open: Option<(PathBuf, std::fs::File)>,
    open_unbuf: Option<(PathBuf, std::fs::File)>,
    aligned: AlignedBuf,
    scratch: Vec<u8>,
    encoded: Vec<u8>,
    last_window: Option<ReadWindow>,
}

const LEGACY_WINDOW_SIZE: usize = 64 << 10;
const SMALL_WINDOW_SIZE: usize = 8 << 10;
const WINDOW_BUDGET: usize = 32 << 20;
const WINDOW_SHARDS: usize = 32;

struct ReadWindow {
    base: u64,
    bytes: Arc<[u8]>,
}

#[derive(Default)]
struct WindowSlot {
    window: Option<ReadWindow>,
    candidate: Option<(u64, u8)>,
}

impl WindowSlot {
    fn admit(&mut self, base: u64, admit_after: u8) -> bool {
        if admit_after == 1 {
            return true;
        }
        let count = self.candidate.filter(|&(at, _)| at == base).map_or(0, |(_, count)| count) + 1;
        if count >= admit_after {
            self.candidate = None;
            return true;
        }
        self.candidate = Some((base, count));
        false
    }
}

struct ReadWindows {
    end: u64,
    size: usize,
    index_bits: u32,
    admit_after: u8,
    local: bool,
    slots: [Mutex<Box<[WindowSlot]>>; WINDOW_SHARDS],
}

static READ_WINDOWS: OnceLock<ReadWindows> = OnceLock::new();

impl ReadWindows {
    fn configured(end: u64) -> Option<Self> {
        let mode = std::env::var_os("LARP_DSTORAGE_ZLIB_READ_WINDOW")?;
        let (size, admit_after) = match mode.to_str()? {
            "1" => (LEGACY_WINDOW_SIZE, 1),
            "small" => (SMALL_WINDOW_SIZE, 3),
            _ => return None,
        };
        let local = std::env::var_os("LARP_DSTORAGE_ZLIB_THREAD_WINDOW").is_some_and(|v| v == "1");
        let slots = WINDOW_BUDGET / size;
        Some(Self {
            end,
            size,
            index_bits: slots.ilog2(),
            admit_after,
            local,
            slots: std::array::from_fn(|_| Mutex::new((0..slots / WINDOW_SHARDS).map(|_| WindowSlot::default()).collect())),
        })
    }

    fn read(&self, file: &std::fs::File, last: &mut Option<ReadWindow>, offset: u64, out: &mut [u8]) -> bool {
        let block = offset / self.size as u64;
        let base = block * self.size as u64;
        let within = (offset - base) as usize;
        if out.is_empty() || out.len() > self.size / 2 || within + out.len() > self.size
            || !base.checked_add(self.size as u64).is_some_and(|end| end <= self.end)
        {
            return false;
        }
        if self.local && let Some(window) = last.as_ref().filter(|window| window.base == base) {
            out.copy_from_slice(&window.bytes[within..within + out.len()]);
            WINDOW_HITS.fetch_add(1, Relaxed);
            return true;
        }
        let index = (block.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (64 - self.index_bits)) as usize;
        let shard = &self.slots[index % WINDOW_SHARDS];
        let index = index / WINDOW_SHARDS;
        if let Ok(mut slots) = shard.try_lock() {
            let slot = &mut slots[index];
            if let Some(window) = slot.window.as_ref().filter(|window| window.base == base) {
                if self.local {
                    let window = ReadWindow { base, bytes: window.bytes.clone() };
                    drop(slots);
                    out.copy_from_slice(&window.bytes[within..within + out.len()]);
                    *last = Some(window);
                } else {
                    out.copy_from_slice(&window.bytes[within..within + out.len()]);
                }
                WINDOW_HITS.fetch_add(1, Relaxed);
                return true;
            }
            // Read the exact payload on a cold miss. A window is worth
            // reading only after the same block has drawn more requests.
            if !slot.admit(base, self.admit_after) {
                return false;
            }
        } else {
            return false;
        }
        let _zone = larp_tracy::zone!("dstorage: fill decoded read window");
        let mut bytes: Arc<[u8]> = if self.size == SMALL_WINDOW_SIZE {
            Arc::new([0; SMALL_WINDOW_SIZE])
        } else {
            Arc::new([0; LEGACY_WINDOW_SIZE])
        };
        let storage = Arc::get_mut(&mut bytes).expect("fresh read window");
        if read_all_at(file, storage, base).is_err() {
            return false;
        }
        WINDOW_LOADS.fetch_add(1, Relaxed);
        out.copy_from_slice(&bytes[within..within + out.len()]);
        if self.local {
            *last = Some(ReadWindow { base, bytes: bytes.clone() });
        }
        let old = shard.try_lock().ok().and_then(|mut slots| slots[index].window.replace(ReadWindow { base, bytes }));
        drop(old);
        true
    }
}

impl Reader {
    const fn new() -> Self {
        Self {
            open: None,
            open_unbuf: None,
            aligned: AlignedBuf::new(),
            scratch: Vec::new(),
            encoded: Vec::new(),
            last_window: None,
        }
    }

    fn open_for(&mut self, path: &Path) {
        let matches = self.open.as_ref().is_some_and(|(p, _)| p == path);
        if !matches {
            self.last_window = None;
            let mut opts = OpenOptions::new();
            opts.read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(reader_flags());
            self.open = opts.open(path).ok().map(|file| (path.to_path_buf(), file));
        }
    }

    fn unbuf_file_for(&mut self, path: &Path) -> Option<&std::fs::File> {
        let matches = self.open_unbuf.as_ref().is_some_and(|(p, _)| p == path);
        if !matches {
        let mut opts = OpenOptions::new();
        opts.read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_NO_BUFFERING);
        self.open_unbuf = opts.open(path).ok().map(|file| (path.to_path_buf(), file));
        }
        self.open_unbuf.as_ref().map(|(_, file)| file)
    }

    fn read_unbuffered_into(&mut self, path: &Path, offset: u64, dst: &mut [u8]) -> bool {
        if dst.is_empty() {
        return true;
        }
        let _zone = larp_tracy::zone!("dstorage: store read (unbuffered)");
        let (aligned_off, lead, aligned_len) = sector_align_range(offset, dst.len());
        if self.unbuf_file_for(path).is_none() {
        return false;
        }
        let Some((_, ref file)) = self.open_unbuf else {
        return false;
        };
        let ok = match self.aligned.ensure(aligned_len) {
        Some(buf) => match read_unbuffered_at(file, buf, aligned_off, lead + dst.len()) {
            Ok(_) => {
                dst.copy_from_slice(&buf[lead..lead + dst.len()]);
                true
            }
            Err(_) => false,
        },
        None => false,
        };
        self.aligned.trim_oversized();
        ok
    }

    fn return_scratch(&mut self, buf: Vec<u8>) {
        if buf.capacity() <= scratch_retain_cap() && buf.capacity() > self.scratch.capacity() {
        self.scratch = buf;
        }
    }

    fn read_payload(&mut self, path: &Path, offset: u64, out: &mut [u8]) -> bool {
        let zone = larp_tracy::zone!("dstorage: read decoded cache payload");
        if zone.on() {
            static TRACE_OFFSETS: OnceLock<bool> = OnceLock::new();
            if *TRACE_OFFSETS.get_or_init(|| std::env::var_os("LARP_TRACY_DSTORAGE_OFFSETS").is_some_and(|v| v == "1")) {
                zone.text(format_args!("offset={offset} bytes={}", out.len()));
            }
        }
        if let Some(bytes) = resident_bytes(offset, out.len()) {
            let _zone = larp_tracy::zone!("dstorage: copy resident decoded payload");
            out.copy_from_slice(bytes);
            count_resident_hit(bytes.len());
            return true;
        }
        let detailed = zone.on() && trace_read_steps();
        let _permit = {
            let _zone = detailed.then(|| larp_tracy::zone!("dstorage: obtain decoded cache read permit"));
            super::read_limit::acquire()
        };
        if unbuffered_enabled() && self.read_unbuffered_into(path, offset, out) {
            return true;
        }
        let file = {
            let _zone = detailed.then(|| larp_tracy::zone!("dstorage: acquire decoded cache handle"));
            self.open_for(path);
            self.open.as_ref().map(|(_, file)| file)
        };
        file.is_some_and(|file| {
            if READ_WINDOWS.get().is_some_and(|windows| windows.read(file, &mut self.last_window, offset, out)) {
                return true;
            }
            let _zone = detailed.then(|| larp_tracy::zone!("dstorage: positioned decoded cache read"));
            read_all_at(file, out, offset).is_ok()
        })
    }

    fn read_record(&mut self, path: &Path, loc: Loc, max_decoded: usize) -> Option<Stored> {
        let mut record = std::mem::take(&mut self.scratch);
        let end = if loc.compressed() {
            let mut encoded = std::mem::take(&mut self.encoded);
            let disk_len = loc.disk_len();
            if encoded.len() < disk_len {
                encoded.resize(disk_len, 0);
            }
            let bytes = &mut encoded[..disk_len];
            let result = self.read_payload(path, loc.payload_offset(), bytes)
                .then_some(())
                .and_then(|()| encoded_len(bytes))
                .filter(|&len| len <= max_decoded)
                .and_then(|len| {
                    if record.len() < len {
                        record.resize(len, 0);
                    }
                    let _zone = larp_tracy::zone!("dstorage: expand compact cache payload");
                    expand_payload(bytes, &mut record[..len], loc.crc).ok()
                });
            if encoded.capacity() <= scratch_retain_cap() {
                self.encoded = encoded;
            }
            result
        } else {
            let len = loc.disk_len();
            if record.len() < len {
                record.resize(len, 0);
            }
            let offset = loc.payload_offset();
            let out = &mut record[..len];
            let hit = if let Some(payloads) = REPEAT_PAYLOADS.get().filter(|payloads| payloads.replace) {
                payloads.read(offset, out, |out| self.read_payload(path, offset, out))
            } else {
                self.read_payload(path, offset, out)
            };
            hit.then_some(len)
        };
        match end {
            Some(end) => Some(Stored::Scratch(ScratchRecord { record, end })),
            None => {
                self.return_scratch(record);
                None
            }
        }
    }
}

fn trace_read_steps() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_TRACY_DSTORAGE_READ_STEPS").is_some_and(|value| value == "1"))
}

thread_local! {
    static READER: RefCell<Reader> = const { RefCell::new(Reader::new()) };
}

pub(super) enum Stored {
    Scratch(ScratchRecord),
    Resident(&'static [u8]),
}

impl Stored {
    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Self::Scratch(record) => &record.record[..record.end],
            Self::Resident(bytes) => bytes,
        }
    }
}

pub(super) struct ScratchRecord {
    record: Vec<u8>,
    end: usize,
}

impl Drop for ScratchRecord {
    fn drop(&mut self) {
        let buf = std::mem::take(&mut self.record);
        if buf.capacity() <= scratch_retain_cap() && !buf.is_empty() {
        let _ = READER.try_with(|cell| {
            if let Ok(mut reader) = cell.try_borrow_mut() {
                reader.return_scratch(buf);
            }
        });
        }
    }
}

pub(crate) struct Kept(Vec<u8>);

impl Drop for Kept {
    fn drop(&mut self) {
        PENDING.fetch_sub(self.0.len() as u64, Relaxed);
    }
}

impl Wanted<'_> {
    /// The raw cache's decoded checksum, for an equivalent read of a much
    /// smaller original stream. Cache entries with short outputs and compact
    /// entries still use their existing readers.
    pub(super) fn original_checksum(&self, source: u32, output: usize) -> Option<u32> {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        if !(64 << 10..=1 << 20).contains(&output) || source == 0 || source as usize > output / 4
            || STATE.load(Acquire) != READY
            || !*ENABLED.get_or_init(|| std::env::var_os("LARP_DSTORAGE_ZLIB_HYBRID").is_some_and(|v| v == "1"))
            || compact_enabled()
        {
            return None;
        }
        let loc = STORE.get()?.lookup(&self.key)?;
        (!loc.compressed() && loc.disk_len() == output).then_some(loc.crc)
    }

    /// A hit inside the mapped view: its bytes there, counted as a hit.
    /// `None` for a miss or an entry the view does not map (the read path
    /// after it counts them).
    pub(crate) fn mapped(&self, mip_buffer: bool) -> Option<&'static [u8]> {
        if STATE.load(Acquire) != READY {
            return None;
        }
        let view = VIEW.get()?;
        // Mip buffers can take a mapped copy without opening title memory or
        // touching every source page first. Keep the positioned read for
        // title destinations when testing just that fast path.
        static BUFFERS_ONLY: OnceLock<bool> = OnceLock::new();
        if !mip_buffer && *BUFFERS_ONLY.get_or_init(|| {
            std::env::var_os("LARP_DSTORAGE_ZLIB_MAPPED_BUFFERS_ONLY").is_some_and(|value| value == "1")
        }) {
            return None;
        }
        let store = STORE.get()?;
        let loc = store.lookup(&self.key)?;
        if loc.compressed() {
            return None;
        }
        let len = loc.disk_len();
        let at = view.at(loc.payload_offset(), len)?;
        HITS.fetch_add(1, Relaxed);
        MAPPED_HITS.fetch_add(1, Relaxed);
        HIT_BYTES.fetch_add(len as u64, Relaxed);
        HIT_DISK_BYTES.fetch_add(len as u64, Relaxed);
        MAX_HIT_BYTES.fetch_max(len as u64, Relaxed);
        maybe_log_summary();
        // SAFETY: the view maps these bytes for the process's life, read-only.
        Some(unsafe { std::slice::from_raw_parts(at, len) })
    }

    /// A copy from the view failed (a page that could not be read in): the
    /// hit counted by [`Self::mapped`] is taken back, and the read calls serve it.
    pub(crate) fn mapped_failed(&self, len: usize) {
        HITS.fetch_sub(1, Relaxed);
        MAPPED_HITS.fetch_sub(1, Relaxed);
        HIT_BYTES.fetch_sub(len as u64, Relaxed);
        HIT_DISK_BYTES.fetch_sub(len as u64, Relaxed);
        MAPPED_FAILED.fetch_add(1, Relaxed);
    }

    /// Zero-copy fast-read directly into an unguarded destination buffer (`Destination::Buffer`).
    /// Uses a single positioned `ReadFile` (`FileExt::seek_read`) directly into `dst[..n]`
    /// without allocating or copying through a scratch buffer.
    pub(crate) fn get_into(&self, dst: &mut [u8]) -> Option<usize> {
        if STATE.load(Acquire) != READY {
        return None;
        }
        let store = STORE.get()?;
        let Some(loc) = store.lookup(&self.key) else {
        MISSES.fetch_add(1, Relaxed);
        maybe_log_summary();
        return None;
        };
        let mut n = loc.disk_len().min(dst.len());
        let hit = if loc.compressed() {
            READER.with_borrow_mut(|reader| reader.read_record(&store.data, loc, self.key.destination_len()))
                .is_some_and(|record| {
                    let bytes = record.bytes();
                    n = bytes.len().min(dst.len());
                    dst[..n].copy_from_slice(&bytes[..n]);
                    true
                })
        } else {
            let offset = loc.payload_offset();
            let read = |out: &mut [u8]| READER.with_borrow_mut(|reader| reader.read_payload(&store.data, offset, out));
            if loc.indexed != 0 && let Some(index) = INDEXED.get() {
                if let Some(bytes) = index.get(loc, n) {
                    dst[..n].copy_from_slice(bytes);
                    true
                } else if read(&mut dst[..n]) {
                    index.remember(loc, &dst[..n]);
                    true
                } else {
                    false
                }
            } else if let Some(payloads) = REPEAT_PAYLOADS.get() {
                payloads.read(offset, &mut dst[..n], read)
            } else {
                read(&mut dst[..n])
            }
        };
        if !hit {
        MISSES.fetch_add(1, Relaxed);
        return None;
        }
        HITS.fetch_add(1, Relaxed);
        if !loc.compressed() {
            DIRECT_HITS.fetch_add(1, Relaxed);
        }
        HIT_BYTES.fetch_add(n as u64, Relaxed);
        let disk_bytes = if loc.compressed() { loc.disk_len() } else { n };
        HIT_DISK_BYTES.fetch_add(disk_bytes as u64, Relaxed);
        MAX_HIT_BYTES.fetch_max(n as u64, Relaxed);
        maybe_log_summary();
        Some(n)
    }

    pub(super) fn get(&self) -> Option<Stored> {
        if STATE.load(Acquire) != READY {
        return None;
        }
        let store = STORE.get()?;
        let Some(loc) = store.lookup(&self.key) else {
            MISSES.fetch_add(1, Relaxed);
            maybe_log_summary();
            return None;
        };
        // The resident bytes are ordinary process memory and stay alive
        // through the guarded title write. Compact records still expand
        // and verify their checksums through the scratch path.
        let resident = if !loc.compressed() && borrow_resident() {
            resident_bytes(loc.payload_offset(), loc.disk_len()).map(|bytes| {
                let _zone = larp_tracy::zone!("dstorage: borrow resident decoded payload");
                count_resident_hit(bytes.len());
                Stored::Resident(bytes)
            })
        } else {
            None
        };
        let Some(stored) = resident.or_else(|| {
            let index = if loc.indexed != 0 { INDEXED.get() } else { None };
            if let Some(bytes) = index.and_then(|table| table.get(loc, loc.disk_len())) {
                return Some(Stored::Resident(bytes));
            }
            let stored = READER.with_borrow_mut(|reader| reader.read_record(&store.data, loc, self.key.destination_len()))?;
            if let Some(table) = index {
                table.remember(loc, stored.bytes());
            }
            Some(stored)
        }) else {
            MISSES.fetch_add(1, Relaxed);
            return None;
        };
        let n = stored.bytes().len() as u64;
        HITS.fetch_add(1, Relaxed);
        HIT_BYTES.fetch_add(n, Relaxed);
        HIT_DISK_BYTES.fetch_add(loc.disk_len() as u64, Relaxed);
        MAX_HIT_BYTES.fetch_max(n, Relaxed);
        maybe_log_summary();
        Some(stored)
    }

    pub(crate) fn keep(&self, bytes: &[u8]) -> Option<Kept> {
        if !WRITING.load(Acquire) || STATE.load(Acquire) != READY {
            return None;
        }
        let n = bytes.len() as u64;
        if n == 0 || n > QUEUE_BYTES {
            return None;
        }
        let mut cur = PENDING.load(Relaxed);
        loop {
            if cur.saturating_add(n) > QUEUE_BYTES {
                DROPPED.fetch_add(1, Relaxed);
                return None;
            }
            match PENDING.compare_exchange_weak(cur, cur + n, Relaxed, Relaxed) {
                Ok(_) => break,
                Err(actual) => cur = actual,
            }
        }
        Some(Kept(bytes.to_vec()))
    }

    pub(crate) fn put(&self, bytes: Kept) {
        if !WRITING.load(Acquire) {
            return;
        }
        let Some(store) = STORE.get() else {
            return;
        };
        let mut q = store.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.push_back(Entry {
            key: self.key,
            path: self.file.path.clone(),
            bytes,
        });
        store.wake.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_payload_preserves_a_short_result_without_touching_its_tail() {
        let plain: Vec<_> = (0..32768).map(|i| (i % 29) as u8).collect();
        let compact = compact_payload(&plain).unwrap();
        let crc = zlib_rs::crc32::crc32(0, &plain);
        let mut out = vec![0x6d; plain.len() + 256];
        assert_eq!(expand_payload(&compact, &mut out, crc), Ok(plain.len()));
        assert_eq!(&out[..plain.len()], plain.as_slice());
        assert!(out[plain.len()..].iter().all(|&b| b == 0x6d));
    }

    #[test]
    fn damaged_and_wrong_length_records_are_cache_misses() {
        let plain = vec![0x53; 32768];
        let mut compact = compact_payload(&plain).unwrap();
        let crc = zlib_rs::crc32::crc32(0, &plain);
        let mut out = vec![0; plain.len() + 1];
        assert_eq!(expand_payload(&compact, &mut out, crc ^ 1), Err(()));
        assert_eq!(expand_payload(&compact, &mut out[..plain.len() - 1], crc), Err(()));
        assert_eq!(expand_payload(&compact[..3], &mut out, crc), Err(()));
        compact[..4].copy_from_slice(&((plain.len() + 1) as u32).to_le_bytes());
        assert_eq!(expand_payload(&compact, &mut out, crc), Err(()));
        assert!(compact_payload(&plain[..128]).is_none());
    }
}

