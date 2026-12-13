//! XGameSave: the user's game saves, kept on the host under the title's
//! data directory, next to persistent local storage (`runtime::Title::
//! saves`), never in the cache. A provider is a folder per user and
//! service configuration, a container a folder in it.
//!
//! An update is all or nothing, as documented: each one writes a complete
//! new version of the container (`v<N>.new/`, unchanged blobs hard-linked
//! from the previous version where possible), written through to disk. One
//! directory rename commits it (`v<N>`); the highest committed version is the container.
//! A crash leaves the old version or the new one, never a mix; leftovers
//! are removed on sight. Deleting a container renames it away first.
//!
//! Names are exact: a version's `manifest` holds the container's name, its
//! display name and the blob names (blob `i` is the file `i`), so case,
//! characters the host forbids, reserved device names and length never
//! reach a file name. A container's folder is its name made safe (and
//! shortened) plus a hash of the exact name, so names differing only in
//! case get different folders. Offline there is no cloud copy, so nothing
//! ever needs a sync.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{CString, c_char, c_void};
use std::io::{Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::xasync::{self, AsyncBlock, E_INVALIDARG};
use super::xgameruntime::{
    Guid, HRESULT, Interface, Methods, Object, S_OK, add_ref, missing, put, text,
};
use super::{storage, xuser};
use crate::runtime;

pub const PROVIDER: Guid = Guid::new(
    0x704c_3f58,
    0xe629,
    0x4cc2,
    [0xb1, 0x97, 0x30, 0x51, 0x1b, 0x99, 0x6f, 0xe2],
);
/// As the title (2026) asks for it; every slot it calls takes
/// the public API's arguments in the same order as under the provider's
/// own id (older titles).
pub const IID_2026: Guid = Guid::new(
    0x1bff_f3af,
    0xf14a,
    0x40a3,
    [0x8e, 0x35, 0x9a, 0xda, 0x90, 0x65, 0x93, 0xf9],
);

pub static OBJECT: Object = Object::new("game save", &VTABLE);
pub const INTERFACES: &[Interface] =
    &[(PROVIDER, PROVIDER, &OBJECT), (PROVIDER, IID_2026, &OBJECT)];

// The public API's error codes.
pub const INVALID_CONTAINER_NAME: HRESULT = 0x8083_0001_u32 as i32;
pub const NO_ACCESS: HRESULT = 0x8083_0002_u32 as i32;
pub const OUT_OF_LOCAL_STORAGE: HRESULT = 0x8083_0003_u32 as i32;
pub const UPDATE_TOO_BIG: HRESULT = 0x8083_0005_u32 as i32;
pub const QUOTA_EXCEEDED: HRESULT = 0x8083_0006_u32 as i32;
pub const BUFFER_TOO_SMALL: HRESULT = 0x8083_0007_u32 as i32;
pub const BLOB_NOT_FOUND: HRESULT = 0x8083_0008_u32 as i32;

/// Per user and title, as documented.
const QUOTA: u64 = 256 << 20;
/// What one update may write in all, as documented.
const MAX_UPDATE: usize = 16 << 20;
const MANIFEST: &str = "manifest";
const PACK: &str = "version.pack";
const PACK_MAGIC: [u8; 8] = *b"LARPSAV1";
/// Readable part of a container's folder name, at most.
const READABLE: usize = 100;

// Order reads and deletes with accepted background writes. As in VODKA,
// the caller reserves the turn before returning, even if its worker starts late.
#[derive(Default)]
struct Order {
    issued: u64,
    finished: u64,
    last_write: u64,
    deadline: Option<std::time::Instant>,
}

#[derive(Default)]
struct Saves {
    order: Mutex<Order>,
    changed: std::sync::Condvar,
}

static SAVES: std::sync::LazyLock<Saves> = std::sync::LazyLock::new(Saves::default);
struct Turn<'a>(&'a Saves);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.order.lock().unwrap_or_else(|e| e.into_inner()).finished += 1;
        self.0.changed.notify_all();
    }
}

impl Saves {
    fn wait(&self, ticket: u64) -> Turn<'_> {
        let order = self.order.lock().unwrap_or_else(|e| e.into_inner());
        drop(self.changed.wait_while(order, |s| s.finished != ticket).unwrap_or_else(|e| e.into_inner()));
        Turn(self)
    }

    fn reserve(&self, begin: impl FnOnce(u64) -> HRESULT) -> HRESULT {
        let mut s = self.order.lock().unwrap_or_else(|e| e.into_inner());
        if s.deadline.is_some() { return xasync::E_ABORT; }
        // pending_with only starts a worker on success. It never waits for it.
        let hr = begin(s.issued);
        if hr >= 0 {
            s.issued += 1;
            s.last_write = s.issued;
        }
        hr
    }

    fn drain(&self, grace: std::time::Duration) -> bool {
        let mut s = self.order.lock().unwrap_or_else(|e| e.into_inner());
        let until = *s.deadline.get_or_insert_with(|| std::time::Instant::now() + grace);
        let (s, _) = self.changed.wait_timeout_while(s, until.saturating_duration_since(std::time::Instant::now()),
            |s| s.finished < s.last_write).unwrap_or_else(|e| e.into_inner());
        s.finished >= s.last_write
    }
}

fn saves_lock() -> Turn<'static> {
    let mut s = SAVES.order.lock().unwrap_or_else(|e| e.into_inner());
    let ticket = s.issued;
    s.issued += 1;
    drop(s);
    SAVES.wait(ticket)
}

/// Keep admission closed through a successful menu restart only.
pub(crate) fn restart(cmd: &mut std::process::Command) -> std::io::Result<()> {
    use std::time::{Duration, Instant};
    let order = SAVES.order.lock().unwrap_or_else(|e| e.into_inner());
    let (mut order, _) = SAVES.changed.wait_timeout_while(order, Duration::from_secs(3),
        |s| s.finished < s.issued).unwrap_or_else(|e| e.into_inner());
    if order.deadline.is_some() || order.finished < order.issued {
        return Err(std::io::Error::other("save operations still pending"));
    }
    cmd.spawn()?;
    order.deadline = Some(Instant::now());
    Ok(())
}

pub fn shutdown() {
    if !SAVES.drain(std::time::Duration::from_secs(3)) {
        tracing::warn!("save: pending write exceeded the shutdown deadline");
    }
}

#[test]
fn pending_writes_precede_reads_and_share_one_exit_deadline() {
    let saves = Saves::default();
    assert!(saves.reserve(|_| E_INVALIDARG) < 0);
    assert_eq!(saves.reserve(|ticket| { assert_eq!(ticket, 0); S_OK }), S_OK);
    let first = saves.wait(0);
    assert!(!saves.drain(std::time::Duration::ZERO));
    assert_eq!(saves.reserve(|_| unreachable!()), xasync::E_ABORT);
    drop(first);
    assert!(saves.drain(std::time::Duration::ZERO));
}

/// `name` as a file name: letters, digits, `-` and `_` stay, every other
/// byte becomes `%XX`. The result never contains a dot.
fn file_name(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The name behind a file name from [`file_name`]; `None` for other files.
fn decode(file: &str) -> Option<String> {
    if file.contains('.') {
        return None;
    }
    let mut out = Vec::new();
    let mut bytes = file.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

/// The container's folder: its name made safe, cut short, then `~` and a
/// hash of the exact name (64-bit FNV-1a, stable across builds).
fn container_dir(root: &Path, name: &str) -> PathBuf {
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    let mut readable = file_name(name);
    readable.truncate(READABLE); // ASCII only
    root.join(format!("{readable}~{hash:016x}"))
}

/// Documented: the path part (up to the last `/`) letters, digits, `_` and
/// `/`; the file part letters, digits, `_`, `.` and `-`, not empty, not
/// ending in `.`, no `..`; 256 characters at most.
fn valid_container(name: &str) -> bool {
    let (path, file) = name.rsplit_once('/').unwrap_or(("", name));
    name.len() <= 256
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'/')
        && !file.is_empty()
        && !file.ends_with('.')
        && !file.contains("..")
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// A committed version of a container.
struct Version {
    dir: PathBuf,
    /// Includes occupied newer numbers whose version could not be read.
    highest: u64,
    name: String,
    display: String,
    blobs: Vec<String>,
    packed: Option<Vec<std::ops::Range<u64>>>,
}

impl Version {
    fn blob(&self, i: usize) -> Source<'_> {
        match &self.packed {
            Some(ranges) => Source::Packed { path: self.dir.join(PACK), bytes: ranges[i].clone() },
            None => Source::Kept(self.dir.join(i.to_string())),
        }
    }

    fn sizes(&self) -> Vec<(String, u64)> {
        self.blobs.iter().enumerate().map(|(i, name)| {
            (name.clone(), self.blob(i).len().unwrap_or(0))
        }).collect()
    }

    fn metadata_path(&self) -> PathBuf {
        self.dir.join(if self.packed.is_some() { PACK } else { MANIFEST })
    }
}

/// The manifest: length-prefixed strings (u32 LE): container name, display
/// name, then each blob name.
fn manifest(name: &str, display: &str, blobs: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for s in [name, display].into_iter().chain(blobs.iter().copied()) {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }
    out
}

fn parse_manifest(bytes: &[u8]) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let (len, tail) = rest.split_first_chunk::<4>()?;
        let len = u32::from_le_bytes(*len) as usize;
        out.push(String::from_utf8(tail.get(..len)?.to_vec()).ok()?);
        rest = &tail[len..];
    }
    (out.len() >= 2).then_some(out)
}

fn version_number(name: &str) -> Option<u64> {
    let digits = name.strip_prefix('v')?;
    if digits.is_empty() || digits.starts_with('0') || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// VIctory's recovery rule: establish a readable version before pruning
/// any older one. A broken newer directory keeps its number, not its priority.
fn current(dir: &Path) -> std::io::Result<Option<Version>> {
    let mut committed = Vec::new();
    let mut highest = 0;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let file = entry.file_name();
        let file = file.to_string_lossy();
        if let Some(n) = version_number(&file) {
            highest = highest.max(n);
            if entry.file_type()?.is_dir() { committed.push(n); }
        } else if file.strip_suffix(".new").and_then(version_number).is_some() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    committed.sort_unstable_by(|a, b| b.cmp(a));
    for (i, number) in committed.iter().enumerate() {
        let path = dir.join(format!("v{number}"));
        let Some((mut names, packed)) = read_version(&path)? else { continue };
        let blobs = names.split_off(2);
        let Ok([name, display]) = <[String; 2]>::try_from(names) else { continue };
        let expected = container_dir(Path::new(""), &name);
        if !dir.file_name().zip(expected.file_name()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b)) {
            continue;
        }
        for old in &committed[i + 1..] {
            let _ = std::fs::remove_dir_all(dir.join(format!("v{old}")));
        }
        return Ok(Some(Version { dir: path, highest, name, display, blobs, packed }));
    }
    if highest == 0 { Ok(None) } else {
        Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "no complete committed save version"))
    }
}

type VersionContents = (Vec<String>, Option<Vec<std::ops::Range<u64>>>);

fn read_version(dir: &Path) -> std::io::Result<Option<VersionContents>> {
    let file = match std::fs::File::open(dir.join(PACK)) {
        Ok(file) => Some(file),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if let Some(mut file) = file {
        let total = file.metadata()?.len();
        let mut header = [0; 12];
        if !read_available(&mut file, &mut header)? || header[..8] != PACK_MAGIC {
            return Ok(None);
        }
        let manifest_len = u32::from_le_bytes(header[8..].try_into().unwrap()) as usize;
        let manifest_end = 12 + manifest_len as u64;
        if manifest_len > MAX_UPDATE || manifest_end > total {
            return Ok(None);
        }
        let mut bytes = vec![0; manifest_len];
        if !read_available(&mut file, &mut bytes)? {
            return Ok(None);
        }
        let Some(names) = parse_manifest(&bytes) else { return Ok(None) };
        let blob_count = names.len() - 2;
        let length_bytes = blob_count * 4;
        let mut offset = manifest_end + length_bytes as u64;
        if offset > total {
            return Ok(None);
        }
        bytes.resize(length_bytes, 0);
        if !read_available(&mut file, &mut bytes)? {
            return Ok(None);
        }
        let mut ranges = Vec::with_capacity(blob_count);
        for length in bytes.chunks_exact(4) {
            let len = u32::from_le_bytes(length.try_into().unwrap()) as u64;
            let Some(next) = offset.checked_add(len).filter(|end| *end <= total) else { return Ok(None) };
            ranges.push(offset..next);
            offset = next;
        }
        return Ok((offset == total).then_some((names, Some(ranges))));
    }

    let manifest = match std::fs::read(dir.join(MANIFEST)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let Some(names) = parse_manifest(&manifest) else { return Ok(None) };
    for i in 0..names.len() - 2 {
        match std::fs::metadata(dir.join(i.to_string())) {
            Ok(m) if m.is_file() => {}
            Ok(_) => return Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        }
    }
    Ok(Some((names, None)))
}

fn read_available(file: &mut std::fs::File, bytes: &mut [u8]) -> std::io::Result<bool> {
    match file.read_exact(bytes) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

/// The version of container `name` in `dir`; none for a missing container
/// or another name that hashes alike.
fn current_named(dir: &Path, name: &str) -> std::io::Result<Option<Version>> {
    match current(dir) {
        Ok(v) => Ok(v.filter(|v| v.name == name)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// A blob of a new version: new data, or the previous version's file.
enum Source<'a> {
    Data(&'a [u8]),
    Kept(PathBuf),
    Packed { path: PathBuf, bytes: std::ops::Range<u64> },
}

impl Source<'_> {
    fn len(&self) -> std::io::Result<u64> {
        match self {
            Self::Data(bytes) => Ok(bytes.len() as u64),
            Self::Kept(path) => std::fs::metadata(path).map(|m| m.len()),
            Self::Packed { bytes, .. } => Ok(bytes.end - bytes.start),
        }
    }

    fn copy_to(&self, mut dst: impl std::io::Write) -> std::io::Result<()> {
        match self {
            Self::Data(bytes) => dst.write_all(bytes),
            Self::Kept(path) => std::io::copy(&mut std::fs::File::open(path)?, &mut dst).map(drop),
            Self::Packed { path, bytes } => {
                let mut input = std::fs::File::open(path)?;
                input.seek(std::io::SeekFrom::Start(bytes.start))?;
                let expected = bytes.end - bytes.start;
                if std::io::copy(&mut input.take(expected), &mut dst)? == expected {
                    Ok(())
                } else {
                    Err(std::io::ErrorKind::UnexpectedEof.into())
                }
            }
        }
    }
}

fn write_through(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_FLAG_WRITE_THROUGH: u32 = 0x8000_0000;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(FILE_FLAG_WRITE_THROUGH)
        .open(path)
}

fn packed_version(manifest: &[u8], blobs: &[(&str, Source<'_>)]) -> std::io::Result<Vec<u8>> {
    let invalid = |_| std::io::Error::from(std::io::ErrorKind::InvalidData);
    if manifest.len() > MAX_UPDATE {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let lengths = blobs.iter().map(|(_, source)| {
        u32::try_from(source.len()?).map_err(invalid)
    }).collect::<std::io::Result<Vec<_>>>()?;
    let bytes = lengths.iter().try_fold(12 + manifest.len() + lengths.len() * 4, |n, &len| {
        n.checked_add(len as usize)
    }).ok_or(std::io::ErrorKind::InvalidData)?;
    if bytes as u64 > QUOTA + 2 * MAX_UPDATE as u64 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut packed = Vec::with_capacity(bytes);
    packed.extend_from_slice(&PACK_MAGIC);
    packed.extend_from_slice(&(u32::try_from(manifest.len()).map_err(invalid)?).to_le_bytes());
    packed.extend_from_slice(manifest);
    for &len in &lengths {
        packed.extend_from_slice(&len.to_le_bytes());
    }
    for ((_, source), len) in blobs.iter().zip(lengths) {
        let before = packed.len();
        source.copy_to(&mut packed)?;
        if packed.len() - before != len as usize {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
    }
    Ok(packed)
}

fn packed_updates() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("LARP_SAVE_PACKED").is_some_and(|v| v == "1"))
}

/// Writes version `number` of the container in `dir` and commits it.
fn commit(
    dir: &Path,
    number: u64,
    name: &str,
    display: &str,
    blobs: &[(&str, Source<'_>)],
) -> std::io::Result<()> {
    commit_version(dir, number, name, display, blobs, packed_updates())
}

fn commit_version(
    dir: &Path,
    number: u64,
    name: &str,
    display: &str,
    blobs: &[(&str, Source<'_>)],
    packed: bool,
) -> std::io::Result<()> {
    let staged = dir.join(format!("v{number}.new"));
    if staged.exists() {
        std::fs::remove_dir_all(&staged)?;
    }
    std::fs::create_dir_all(&staged)?;
    let names: Vec<&str> = blobs.iter().map(|(n, _)| *n).collect();
    let manifest = manifest(name, display, &names);
    if packed {
        // A single durable write carries the metadata and all the blobs.
        // NTFS may flush its journal for each write-through operation.
        let bytes = packed_version(&manifest, blobs)?;
        write_through(&staged.join(PACK))?.write_all(&bytes)?;
    } else {
        for (i, (_, source)) in blobs.iter().enumerate() {
            let path = staged.join(i.to_string());
            if let Source::Kept(from) = source
                && std::fs::hard_link(from, &path).is_ok()
            {
                continue;
            }
            source.copy_to(write_through(&path)?)?;
        }
        write_through(&staged.join(MANIFEST))?.write_all(&manifest)?;
    }
    std::fs::rename(&staged, dir.join(format!("v{number}")))?;
    Ok(())
}

/// The containers under a provider's root, by exact name; containers in
/// the old one-file-per-blob layout are converted first.
fn containers(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let path = entry.path();
        let file = entry.file_name().to_string_lossy().into_owned();
        if !path.is_dir() {
            continue;
        }
        if file.ends_with(".gone") {
            let _ = std::fs::remove_dir_all(&path);
        } else if file.contains('~') {
            if let Ok(Some(v)) = current(&path) {
                out.push((v.name, path));
            }
        } else if let Some(name) = decode(&file)
            && let Some(dir) = migrate(root, &name, &path)
        {
            out.push((name, dir));
        }
    }
    out.sort();
    out
}

// Match exact names even on case-insensitive volumes. A failed import must
// never let an incremental update silently shadow the previous slot.
fn legacy_dir(root: &Path, name: &str) -> std::io::Result<Option<PathBuf>> {
    let entries = match std::fs::read_dir(root) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let mut found = None;
    for entry in entries {
        let entry = entry?;
        if entry.file_name().to_str().and_then(decode).as_deref() != Some(name) { continue; }
        if !entry.file_type()?.is_dir() || found.is_some() {
            return Err(std::io::Error::other("ambiguous legacy slot"));
        }
        for file in std::fs::read_dir(entry.path())? {
            if file?.file_name().to_str().and_then(decode).is_some() {
                found = Some(entry.path());
                break;
            }
        }
    }
    Ok(found)
}

/// Commit the whole legacy save before retiring any of its files.
fn migrate(root: &Path, name: &str, old: &Path) -> Option<PathBuf> {
    use std::fs;

    let dir = container_dir(root, name);
    if !fs::symlink_metadata(old).ok()?.is_dir()
        || (dir.try_exists().ok()? && (!fs::symlink_metadata(&dir).ok()?.is_dir() || current(&dir).ok()?.is_some()))
    {
        return None;
    }
    let mut display = None;
    let mut blobs = Vec::new();
    let mut remaining = QUOTA;
    for entry in fs::read_dir(old).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();
        let file = entry.file_name();
        if file == ".display" {
            if !entry.file_type().ok()?.is_file() { return None; }
            display = Some(fs::read_to_string(path).ok()?);
        } else if let Some(blob) = decode(file.to_str()?) {
            let meta = fs::symlink_metadata(&path).ok()?;
            if !meta.is_file() { return None; }
            remaining = remaining.checked_sub(meta.len())?;
            let data = fs::read(&path).ok()?;
            if data.len() as u64 != meta.len() { return None; }
            blobs.push((blob, path, data));
        }
    }
    blobs.sort_by(|a, b| a.0.cmp(&b.0));
    if blobs.is_empty() || blobs.windows(2).any(|w| w[0].0 == w[1].0) { return None; }
    let sources: Vec<_> = blobs.iter().map(|(n, _, d)| (n.as_str(), Source::Data(d))).collect();
    commit(&dir, 1, name, display.as_deref().unwrap_or(""), &sources).ok()?;
    for (_, path, data) in blobs {
        if fs::read(&path).is_ok_and(|now| now == data) {
            let _ = fs::remove_file(path);
        }
    }
    if let Some(display) = display
        && fs::read_to_string(old.join(".display")).is_ok_and(|now| now == display)
    {
        let _ = fs::remove_file(old.join(".display"));
    }
    let _ = fs::remove_dir(old);
    Some(dir)
}

#[test]
fn legacy_blob_failure_preserves_the_save_for_retry() {
    use std::fs;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("larp-migrate-{}-{nonce}", std::process::id()));
    let old = root.join("slot");
    fs::create_dir_all(old.join("second")).unwrap();
    fs::write(old.join("first"), b"keep").unwrap();
    fs::write(old.join("extra.bak"), b"backup").unwrap();
    assert!(migrate(&root, "slot", &old).is_none());
    assert!(!container_dir(&root, "slot").exists());
    assert_eq!(fs::read(old.join("first")).unwrap(), b"keep");
    let update = Update { name: "slot".into(), dir: container_dir(&root, "slot"), display: None,
        changes: vec![("third".into(), Some(Arc::from(&b"next"[..])))] };
    assert_eq!(update.submit(saves_lock()), NO_ACCESS);
    assert!(!update.dir.exists());
    fs::remove_dir(old.join("second")).unwrap();
    fs::write(old.join("second"), b"retry").unwrap();
    assert_eq!(update.submit(saves_lock()), S_OK);
    assert_eq!(current(&update.dir).unwrap().unwrap().blobs, ["first", "second", "third"]);
    assert_eq!(fs::read(old.join("extra.bak")).unwrap(), b"backup");
    fs::write(old.join("first"), b"leftover").unwrap();
    assert_eq!(delete(&root, "slot"), S_OK);
    assert!(containers(&root).is_empty());
    assert_eq!(fs::read(update.dir.with_extension("legacy").join("first")).unwrap(), b"leftover");
    fs::remove_dir_all(root).unwrap();
}

fn used_bytes(root: &Path) -> u64 {
    containers(root)
        .iter()
        .filter_map(|(name, dir)| current_named(dir, name).ok().flatten())
        .map(|v| v.sizes().iter().map(|(_, size)| size).sum::<u64>())
        .sum()
}

struct Provider {
    root: PathBuf,
}
struct Container {
    name: String,
    dir: PathBuf,
}
#[derive(Clone)]
struct Update {
    name: String,
    dir: PathBuf,
    display: Option<String>,
    /// Blob writes (`Some`) and deletions (`None`), in order.
    changes: Vec<(String, Option<Arc<[u8]>>)>,
}

/// A handle we gave out.
fn get<'a, T>(handle: *const T) -> Option<&'a T> {
    // SAFETY: handles are boxes we created and the title has not closed.
    unsafe { handle.as_ref() }
}
fn give<T>(value: T) -> *mut T {
    Box::into_raw(Box::new(value))
}
fn take<T>(handle: *mut T) {
    if !handle.is_null() {
        // SAFETY: as in `get`; closing ends the handle.
        drop(unsafe { Box::from_raw(handle) });
    }
}

impl Provider {
    /// The provider for the only user and `config` (the service
    /// configuration id), under `saves`. An empty id names no
    /// configuration, like none: as a folder name it would be the user's
    /// folder itself, where the other configurations' folders are.
    fn open(saves: &Path, config: Option<&str>) -> Result<Provider, HRESULT> {
        let config = config.filter(|c| !c.is_empty()).unwrap_or("default");
        let root = saves
            .join(format!("{:016X}", xuser::XUID))
            .join(file_name(config));
        std::fs::create_dir_all(&root).map_err(|_| NO_ACCESS)?;
        let _saves = saves_lock();
        containers(&root); // converts old containers now
        Ok(Provider { root })
    }

    fn remaining(&self) -> u64 {
        let _saves = saves_lock();
        remaining(&self.root)
    }

    fn container(&self, name: &str) -> Container {
        Container {
            name: name.to_owned(),
            dir: container_dir(&self.root, name),
        }
    }
}

/// Quota left under a provider's root, or less if the host disk is fuller.
fn remaining(root: &Path) -> u64 {
    QUOTA
        .saturating_sub(used_bytes(root))
        .min(storage::disk_free(root))
}

/// Why an update writing `written` bytes, `replaced` of them over blobs it
/// replaces, does not fit: past the per-user quota (`used` bytes kept), or
/// past the host disk's `free` bytes, which is not the user's quota (the
/// new version is written before the old one goes, so nothing it replaces
/// counts there).
fn no_room(written: u64, replaced: u64, used: u64, free: u64) -> Option<HRESULT> {
    if written > QUOTA.saturating_sub(used) + replaced {
        Some(QUOTA_EXCEEDED)
    } else if written > free {
        Some(OUT_OF_LOCAL_STORAGE)
    } else {
        None
    }
}

fn io_error(dir: &Path, e: &std::io::Error) -> HRESULT {
    tracing::warn!(dir = %dir.display(), %e, "game save: failed");
    if e.kind() == std::io::ErrorKind::StorageFull {
        OUT_OF_LOCAL_STORAGE
    } else {
        NO_ACCESS
    }
}

impl Update {
    /// Applies the update as one new version of the container.
    fn submit(&self, _turn: Turn<'_>) -> HRESULT {
        let _zone = larp_tracy::zone!("save: commit update");
        let root = self.dir.parent().unwrap_or(&self.dir);
        let mut current = match current(&self.dir) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return io_error(&self.dir, &e),
        };
        if current.is_none() {
            match legacy_dir(root, &self.name) {
                Ok(Some(old)) => {
                    if migrate(root, &self.name, &old).is_none() { return NO_ACCESS; }
                    let Ok(Some(version)) = current_named(&self.dir, &self.name) else { return NO_ACCESS };
                    current = Some(version);
                }
                Err(e) => return io_error(root, &e),
                Ok(None) => {}
            }
        }
        if current.as_ref().is_some_and(|v| v.name != self.name) {
            // Another container's name hashes alike: never mix the two.
            return NO_ACCESS;
        }
        // The blobs after the update: name → new data or the kept file.
        let mut blobs: Vec<(&str, Source<'_>)> = current
            .iter()
            .flat_map(|v| {
                let kept = v.blobs.iter().enumerate();
                kept.map(|(i, n)| (n.as_str(), v.blob(i)))
            })
            .collect();
        for (name, data) in &self.changes {
            blobs.retain(|(n, _)| n != name);
            if let Some(data) = data {
                blobs.push((name, Source::Data(data)));
            }
        }
        blobs.sort_by(|a, b| a.0.cmp(b.0));
        let written: usize = blobs
            .iter()
            .map(|(_, s)| match s {
                Source::Data(d) => d.len(),
                Source::Kept(_) | Source::Packed { .. } => 0,
            })
            .sum();
        if written > MAX_UPDATE {
            return UPDATE_TOO_BIG;
        }
        let replaced: u64 = current.as_ref().map_or(0, |v| {
            let sizes = v.sizes();
            let changed = sizes.iter().filter(|(n, _)| self.changes.iter().any(|(c, _)| c == n));
            changed.map(|(_, size)| size).sum()
        });
        let free = storage::disk_free(root);
        if let Some(hr) = no_room(written as u64, replaced, used_bytes(root), free) {
            return hr;
        }
        let display = self.display.as_deref();
        let display = display.or(current.as_ref().map(|v| v.display.as_str()));
        let Some(number) = current.as_ref().map_or(Some(1), |v| v.highest.checked_add(1)) else { return NO_ACCESS };
        let packed = packed_updates();
        if packed {
            let Some(required) = blobs.iter().try_fold(12 + self.name.len() as u64 + display.unwrap_or("").len() as u64 + 8, |sum, (name, source)| {
                sum.checked_add(name.len() as u64 + 8)?.checked_add(source.len().ok()?)
            }) else { return NO_ACCESS };
            if required > free {
                return OUT_OF_LOCAL_STORAGE;
            }
        }
        if let Err(e) = commit_version(&self.dir, number, &self.name, display.unwrap_or(""), &blobs, packed) {
            return io_error(&self.dir, &e);
        }
        // The old version is garbage now; a crash here leaves it for later.
        if let Some(old) = &current {
            let _ = std::fs::remove_dir_all(&old.dir);
        }
        S_OK
    }
}

#[cfg(test)]
#[test]
fn a_packed_version_round_trips_and_a_torn_successor_is_ignored() {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("larp-packed-{}-{nonce}", std::process::id()));
    let dir = container_dir(&root, "slot");
    let blobs = [("a", Source::Data(b"123")), ("b", Source::Data(b""))];
    commit_version(&dir, 1, "slot", "seen", &blobs, true).unwrap();
    let c = Container { dir: dir.clone(), name: "slot".into() };
    assert_eq!(read(&c, None).unwrap(), [("a".into(), b"123".to_vec()), ("b".into(), Vec::new())]);
    let packed = std::fs::read(dir.join("v1").join(PACK)).unwrap();
    std::fs::create_dir(dir.join("v2")).unwrap();
    std::fs::write(dir.join("v2").join(PACK), &packed[..packed.len() - 1]).unwrap();
    let last = current(&dir).unwrap().unwrap();
    assert_eq!(last.highest, 2);
    assert_eq!(last.display, "seen");
    assert_eq!(last.sizes(), [("a".into(), 3), ("b".into(), 0)]);
    commit_version(&dir, 3, "slot", "seen", &[("a", last.blob(0))], false).unwrap();
    assert_eq!(read(&c, None).unwrap(), [("a".into(), b"123".to_vec())]);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(test)]
#[test]
fn a_bad_newer_version_does_not_displace_the_last_complete_save() {
    let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("larp-recover-{}-{unique}", std::process::id()));
    let dir = container_dir(&root, "test");
    commit(&dir, 1, "test", "", &[("checkpoint", Source::Data(b"last good"))]).unwrap();
    std::fs::create_dir(dir.join("v2")).unwrap();
    std::fs::write(dir.join("v2/manifest"), b"torn").unwrap();
    std::fs::create_dir(dir.join("v3")).unwrap();
    std::fs::write(dir.join("v3/manifest"), manifest("test", "", &["missing"])).unwrap();
    commit(&dir, 4, "another slot", "", &[("checkpoint", Source::Data(b"wrong slot"))]).unwrap();
    std::fs::create_dir(dir.join("v09")).unwrap();
    let c = Container { dir: dir.clone(), name: "test".into() };
    assert_eq!(read(&c, None).unwrap()[0].1, b"last good");
    let update = Update { dir: dir.clone(), name: "test".into(), display: None,
        changes: vec![("checkpoint".into(), Some(Arc::from(&b"next"[..])))] };
    assert_eq!(update.submit(saves_lock()), S_OK);
    assert!(dir.join("v5/manifest").is_file());
    assert_eq!(read(&c, None).unwrap()[0].1, b"next");
    assert!(dir.join("v09").is_dir());
    std::fs::remove_dir_all(root).unwrap();
}

/// Deletes a container: renamed away (one step), then removed.
fn delete(root: &Path, name: &str) -> HRESULT {
    let _saves = saves_lock();
    let dir = container_dir(root, name);
    let version = match current_named(&dir, name) {
        Ok(v) => v,
        Err(e) => return io_error(&dir, &e),
    };
    // Leftovers from failed cleanup must not resurrect a deleted slot.
    match legacy_dir(root, name) {
        Ok(Some(old)) => {
            let backup = dir.with_extension("legacy");
            if backup.try_exists().unwrap_or(true) { return NO_ACCESS; }
            if let Err(e) = std::fs::rename(old, backup) { return io_error(root, &e); }
        }
        Err(e) => return io_error(root, &e),
        Ok(None) => {}
    }
    if version.is_none() { return S_OK; }
    let gone = dir.with_extension("gone");
    let _ = std::fs::remove_dir_all(&gone);
    if let Err(e) = std::fs::rename(&dir, &gone) {
        return io_error(&dir, &e);
    }
    let _ = std::fs::remove_dir_all(&gone);
    S_OK
}

/// Reads the named blobs (all of them for `None`) of a container.
fn read(c: &Container, names: Option<Vec<String>>) -> Result<Vec<(String, Vec<u8>)>, HRESULT> {
    let _saves = saves_lock();
    let version = current_named(&c.dir, &c.name)
        .map_err(|e| io_error(&c.dir, &e))?
        .ok_or(BLOB_NOT_FOUND)?;
    let names = names.unwrap_or_else(|| version.blobs.clone());
    names
        .into_iter()
        .map(|name| {
            let i = version.blobs.iter().position(|b| *b == name).ok_or(BLOB_NOT_FOUND)?;
            let mut data = Vec::new();
            version.blob(i).copy_to(&mut data).map_err(|e| io_error(&c.dir, &e))?;
            Ok((name, data))
        })
        .collect()
}

/// One blob as the public API lays it out: name, size, data.
const BLOB: usize = 24;

/// Blobs laid out as the title reads them: the blob array, then each name
/// (NUL-terminated) and its data, with pointers `base` plus offset.
fn layout(blobs: &[(String, Vec<u8>)], base: usize) -> Vec<u8> {
    let mut out = vec![0u8; blobs.len() * BLOB];
    for (i, (name, data)) in blobs.iter().enumerate() {
        let name_at = base + out.len();
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        let data_at = base + out.len();
        out.extend_from_slice(data);
        let entry = &mut out[i * BLOB..(i + 1) * BLOB];
        entry[..8].copy_from_slice(&name_at.to_le_bytes());
        entry[8..12].copy_from_slice(&(data.len() as u32).to_le_bytes());
        entry[16..].copy_from_slice(&data_at.to_le_bytes());
    }
    out
}

/// The names a title passes (`count` strings, or all blobs if null).
fn names(names: *const *const c_char, count: u32) -> Option<Vec<String>> {
    if names.is_null() {
        return None;
    }
    // SAFETY: the title passes `count` strings.
    let names = unsafe { std::slice::from_raw_parts(names, count as usize) };
    Some(names.iter().map(|&n| text(n).unwrap_or_default()).collect())
}

type This = *const Object;
type ContainerCallback = extern "system" fn(*const ContainerInfo, *mut c_void) -> bool;
type BlobCallback = extern "system" fn(*const BlobInfo, *mut c_void) -> bool;

#[repr(C)]
pub struct ContainerInfo {
    pub name: *const c_char,
    pub display_name: *const c_char,
    pub blob_count: u32,
    pub total_size: u64,
    pub last_modified: i64,
    pub needs_sync: bool,
}

#[repr(C)]
pub struct BlobInfo {
    pub name: *const c_char,
    pub size: u32,
}

/// Calls `callback` with the information of each container that passes
/// `keep` until it returns false; never under our lock (it may call us).
fn report(root: &Path, keep: impl Fn(&str) -> bool, context: *mut c_void, callback: ContainerCallback) {
    let infos: Vec<(CString, CString, u32, u64, i64)> = {
        let _saves = saves_lock();
        containers(root)
            .into_iter()
            .filter(|(name, _)| keep(name))
            .filter_map(|(name, dir)| current_named(&dir, &name).ok().flatten())
            .map(|v| {
                let modified = std::fs::metadata(v.metadata_path())
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64);
                let size = v.sizes().iter().map(|(_, s)| s).sum();
                let count = v.blobs.len() as u32;
                (cstring(&v.name), cstring(&v.display), count, size, modified)
            })
            .collect()
    };
    for (name, display, blob_count, total_size, last_modified) in &infos {
        let info = ContainerInfo {
            name: name.as_ptr(),
            display_name: display.as_ptr(),
            blob_count: *blob_count,
            total_size: *total_size,
            last_modified: *last_modified,
            needs_sync: false,
        };
        if !callback(&info, context) {
            break;
        }
    }
}

fn cstring(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

static INIT: u8 = 0;
static QUOTA_CALL: u8 = 0;
static DELETE: u8 = 0;
static READ: u8 = 0;
static SUBMIT: u8 = 0;

extern "system" fn initialize_async(
    _: This,
    _user: *const c_void,
    config: *const c_char,
    _sync_on_demand: bool,
    block: *mut AsyncBlock,
) -> HRESULT {
    let saves = runtime::title().saves();
    let result = if saves.parent().is_none_or(|p| p.as_os_str().is_empty()) {
        Err(NO_ACCESS)
    } else {
        Provider::open(&saves, text(config).as_deref()).map(|p| xasync::bytes(give(p)))
    };
    xasync::finished_with(block, (&raw const INIT).cast(), result)
}
extern "system" fn initialize_result(
    _: This,
    block: *mut AsyncBlock,
    out: *mut *mut Provider,
) -> HRESULT {
    xasync::result(block, (&raw const INIT).cast(), out)
}
extern "system" fn close_provider(_: This, provider: *mut Provider) {
    take(provider);
}

extern "system" fn quota_async(
    _: This,
    provider: *const Provider,
    block: *mut AsyncBlock,
) -> HRESULT {
    let result = get(provider)
        .ok_or(E_INVALIDARG)
        .map(|p| xasync::bytes(p.remaining() as i64));
    xasync::finished_with(block, (&raw const QUOTA_CALL).cast(), result)
}
extern "system" fn quota_result(_: This, block: *mut AsyncBlock, out: *mut i64) -> HRESULT {
    xasync::result(block, (&raw const QUOTA_CALL).cast(), out)
}

extern "system" fn delete_async(
    _: This,
    provider: *const Provider,
    name: *const c_char,
    block: *mut AsyncBlock,
) -> HRESULT {
    let hr = match (get(provider), text(name)) {
        (Some(p), Some(name)) if valid_container(&name) => delete(&p.root, &name),
        (Some(_), Some(_)) => INVALID_CONTAINER_NAME,
        _ => E_INVALIDARG,
    };
    xasync::finished(block, (&raw const DELETE).cast(), hr)
}
extern "system" fn delete_result(_: This, block: *mut AsyncBlock) -> HRESULT {
    let none = std::ptr::null_mut();
    xasync::XAsyncGetResult(block, (&raw const DELETE).cast(), 0, none, none.cast())
}

/// Reports the container if it exists; a missing one is no error, the
/// callback just does not run.
extern "system" fn container_info(
    _: This,
    provider: *const Provider,
    name: *const c_char,
    context: *mut c_void,
    callback: Option<ContainerCallback>,
) -> HRESULT {
    let (Some(p), Some(name), Some(callback)) = (get(provider), text(name), callback) else {
        return E_INVALIDARG;
    };
    if !valid_container(&name) {
        return INVALID_CONTAINER_NAME;
    }
    report(&p.root, |n| n == name, context, callback);
    S_OK
}

extern "system" fn enumerate_containers(
    _: This,
    provider: *const Provider,
    context: *mut c_void,
    callback: Option<ContainerCallback>,
) -> HRESULT {
    let (Some(p), Some(callback)) = (get(provider), callback) else {
        return E_INVALIDARG;
    };
    report(&p.root, |_| true, context, callback);
    S_OK
}

/// The container exists once an update to it is submitted.
extern "system" fn create_container(
    _: This,
    provider: *const Provider,
    name: *const c_char,
    out: *mut *mut Container,
) -> HRESULT {
    let (Some(p), Some(name)) = (get(provider), text(name)) else {
        return E_INVALIDARG;
    };
    if !valid_container(&name) {
        return INVALID_CONTAINER_NAME;
    }
    put(out, give(p.container(&name)))
}
extern "system" fn close_container(_: This, container: *mut Container) {
    take(container);
}

extern "system" fn enumerate_blobs(
    _: This,
    container: *const Container,
    prefix: *const c_char,
    context: *mut c_void,
    callback: Option<BlobCallback>,
) -> HRESULT {
    let (Some(c), Some(callback)) = (get(container), callback) else {
        return E_INVALIDARG;
    };
    let prefix = text(prefix).unwrap_or_default();
    let blobs = {
        let _saves = saves_lock();
        let version = current_named(&c.dir, &c.name).ok().flatten();
        version.map(|v| v.sizes()).unwrap_or_default()
    };
    for (name, size) in blobs.into_iter().filter(|(n, _)| n.starts_with(&prefix)) {
        let name = cstring(&name);
        let info = BlobInfo {
            name: name.as_ptr(),
            size: size as u32,
        };
        if !callback(&info, context) {
            break;
        }
    }
    S_OK
}

extern "system" fn read_blobs(
    _: This,
    container: *const Container,
    blob_names: *const *const c_char,
    count: *mut u32,
    size: usize,
    out: *mut u8,
) -> HRESULT {
    let Some(c) = get(container) else {
        return E_INVALIDARG;
    };
    // SAFETY: the title passes its count.
    let wanted = unsafe { count.as_ref() }.copied().unwrap_or(0);
    let blobs = match read(c, names(blob_names, wanted)) {
        Ok(blobs) => blobs,
        Err(hr) => return hr,
    };
    let bytes = layout(&blobs, out as usize);
    if out.is_null() || size < bytes.len() {
        return BUFFER_TOO_SMALL;
    }
    // SAFETY: the buffer holds `size` bytes, checked above.
    unsafe { out.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
    put(count, blobs.len() as u32)
}

/// Read at once; the result holds the layout with pointers relative to the
/// title's buffer, fixed up when the title takes it.
extern "system" fn read_async(
    _: This,
    container: *const Container,
    blob_names: *const *const c_char,
    count: u32,
    block: *mut AsyncBlock,
) -> HRESULT {
    let result = match get(container) {
        Some(c) => read(c, names(blob_names, count)).map(|blobs| layout(&blobs, 0)),
        None => Err(E_INVALIDARG),
    };
    xasync::finished_with(block, (&raw const READ).cast(), result)
}
extern "system" fn read_result(
    _: This,
    block: *mut AsyncBlock,
    size: usize,
    out: *mut u8,
    count: *mut u32,
) -> HRESULT {
    let mut used = 0;
    let hr = xasync::XAsyncGetResult(block, (&raw const READ).cast(), size, out.cast(), &mut used);
    // The documented error for a small buffer; the result stays for a
    // retry with a larger one.
    if hr == xasync::E_NOT_SUFFICIENT_BUFFER {
        return BUFFER_TOO_SMALL;
    }
    if hr < 0 {
        return hr;
    }
    // The first name follows the blob array, so its offset gives the count.
    let blobs = if used == 0 {
        0
    } else {
        // SAFETY: the result holds at least one blob entry.
        unsafe { out.cast::<usize>().read_unaligned() / BLOB }
    };
    for i in 0..blobs {
        for field in [0, 16] {
            // SAFETY: within the blob array just written.
            unsafe {
                let p = out.add(i * BLOB + field).cast::<usize>();
                p.write_unaligned(p.read_unaligned() + out as usize);
            }
        }
    }
    put(count, blobs as u32)
}

extern "system" fn create_update(
    _: This,
    container: *const Container,
    display: *const c_char,
    out: *mut *mut Update,
) -> HRESULT {
    let Some(c) = get(container) else {
        return E_INVALIDARG;
    };
    put(
        out,
        give(Update {
            name: c.name.clone(),
            dir: c.dir.clone(),
            display: text(display),
            changes: Vec::new(),
        }),
    )
}
extern "system" fn close_update(_: This, update: *mut Update) {
    take(update);
}

extern "system" fn write_blob(
    _: This,
    update: *mut Update,
    name: *const c_char,
    data: *const u8,
    size: usize,
) -> HRESULT {
    let _zone = larp_tracy::zone!("save: copy payload", "{} B", size);
    // SAFETY: a handle we gave out; the title does not use it concurrently.
    let (Some(update), Some(name)) = (unsafe { update.as_mut() }, text(name)) else {
        return E_INVALIDARG;
    };
    if name.is_empty() || (data.is_null() && size > 0) {
        return E_INVALIDARG;
    }
    if size > MAX_UPDATE {
        return UPDATE_TOO_BIG;
    }
    let data = if size == 0 {
        Arc::from([])
    } else {
        // SAFETY: the title passes `size` bytes.
        Arc::from(unsafe { std::slice::from_raw_parts(data, size) })
    };
    update.changes.push((name, Some(data)));
    S_OK
}

extern "system" fn delete_blob(_: This, update: *mut Update, name: *const c_char) -> HRESULT {
    // SAFETY: as in `write_blob`.
    match (unsafe { update.as_mut() }, text(name)) {
        (Some(update), Some(name)) if !name.is_empty() => {
            update.changes.push((name, None));
            S_OK
        }
        _ => E_INVALIDARG,
    }
}

extern "system" fn submit_async(_: This, update: *const Update, block: *mut AsyncBlock) -> HRESULT {
    let _zone = larp_tracy::zone!("save: enqueue commit");
    let Some(update) = get(update).cloned() else {
        return xasync::finished(block, (&raw const SUBMIT).cast(), E_INVALIDARG);
    };
    SAVES.reserve(|ticket| {
        xasync::pending_with(block, (&raw const SUBMIT).cast(), move || {
            let hr = update.submit(SAVES.wait(ticket));
            if hr < 0 { Err(hr) } else { Ok(Vec::new()) }
        })
    })
}
extern "system" fn submit_result(_: This, block: *mut AsyncBlock) -> HRESULT {
    let none = std::ptr::null_mut();
    xasync::XAsyncGetResult(block, (&raw const SUBMIT).cast(), 0, none, none.cast())
}

static VTABLE: Methods<30> = Methods([
    missing::<0> as *const (),
    add_ref as *const (),
    add_ref as *const (),
    missing::<3> as *const (),         // 0x18 initialize (blocking)
    initialize_async as *const (),     // 0x20
    initialize_result as *const (),    // 0x28
    close_provider as *const (),       // 0x30
    missing::<7> as *const (),         // 0x38 remaining quota (blocking)
    quota_async as *const (),          // 0x40
    quota_result as *const (),         // 0x48
    missing::<10> as *const (),        // 0x50 delete (blocking)
    delete_async as *const (),         // 0x58
    delete_result as *const (),        // 0x60
    container_info as *const (),       // 0x68
    enumerate_containers as *const (), // 0x70
    missing::<15> as *const (),        // 0x78 by name prefix
    create_container as *const (),     // 0x80
    close_container as *const (),      // 0x88
    missing::<18> as *const (),        // 0x90 all blob info
    enumerate_blobs as *const (),      // 0x98 by name prefix
    read_blobs as *const (),           // 0xa0
    read_async as *const (),           // 0xa8
    read_result as *const (),          // 0xb0
    create_update as *const (),        // 0xb8
    close_update as *const (),         // 0xc0
    write_blob as *const (),           // 0xc8
    delete_blob as *const (),          // 0xd0
    missing::<27> as *const (),        // 0xd8 submit (blocking)
    submit_async as *const (),         // 0xe0
    submit_result as *const (),        // 0xe8
]);
