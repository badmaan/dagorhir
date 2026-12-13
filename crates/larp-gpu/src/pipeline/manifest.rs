//! Skip describing unrequested startup pipelines whose exact blob already exists.
//! Adapted from LarpCity's warm manifest as shipped in Vodka v0.5.5 (GPL-3.0-or-later).
//! This index never supplies a blob to a draw. A requested pipeline builds its
//! current description and opens the blob named by that description as usual.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::{Acquire, Relaxed, Release}};
use std::sync::{Mutex, OnceLock, RwLock};

const TAG: &[u8; 8] = b"LARPWM01";
const HEADER: usize = TAG.len() + 32;
const KEY: usize = 16;
type Entries = HashMap<[u8; KEY], [u8; KEY]>;

struct Manifest {
    identity: [u8; 32],
    path: PathBuf,
    entries: RwLock<Entries>,
}

static MANIFEST: OnceLock<Manifest> = OnceLock::new();
static WRITING: Mutex<()> = Mutex::new(());
static DIRTY: AtomicBool = AtomicBool::new(false);
pub(super) static SKIPPED: AtomicU64 = AtomicU64::new(0);

pub(super) fn load() {
    if !std::env::var_os("LARP_WARM_MANIFEST").is_some_and(|value| value == "1") {
        return;
    }
    let began = std::time::Instant::now();
    if crate::host::host().is_none() {
        return;
    }
    let Some(dir) = super::blobs::scoped_entries() else { return };
    let identity = match identity(dir) {
        Ok(identity) => identity,
        Err(error) => {
            tracing::warn!(%error, "pipeline warm manifest: identity unavailable");
            return;
        }
    };
    // A different build or settings profile can warm in the same blob tree.
    let fingerprint = blake3::Hash::from_bytes(identity);
    let file = format!("warm-manifest-{fingerprint}.bin");
    let path = dir.join(file);
    let entries = match fs::read(&path) {
        Ok(bytes) => decode(&bytes, &identity).unwrap_or_default(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Entries::new(),
        Err(error) => {
            tracing::warn!(%error, "pipeline warm manifest: read failed");
            Entries::new()
        }
    };
    let count = entries.len();
    if MANIFEST.set(Manifest { identity, path, entries: RwLock::new(entries) }).is_ok() {
        tracing::info!(identity = %fingerprint, entries = count, ms = began.elapsed().as_millis() as u64, "pipeline warm manifest: loaded");
    }
}

pub(super) fn skip_unrequested_recipes() -> bool {
    MANIFEST.get().is_some_and(|manifest| {
        !manifest.entries.read().unwrap_or_else(|error| error.into_inner()).is_empty()
    }) && std::env::var_os("LARP_WARM_MANIFEST_SKIP_RECIPES").is_some_and(|value| value == "1")
}

pub(super) fn has_blob(key: &str) -> bool {
    let Some(manifest) = MANIFEST.get() else { return false };
    let Some(key) = parse_key(key) else { return false };
    let name = manifest.entries.read().unwrap_or_else(|error| error.into_inner()).get(&key).copied();
    name.is_some_and(|name| {
        let mut text = [0; KEY * 2];
        for (byte, pair) in name.iter().zip(text.chunks_exact_mut(2)) {
            const DIGITS: &[u8] = b"0123456789abcdef";
            pair[0] = DIGITS[usize::from(byte >> 4)];
            pair[1] = DIGITS[usize::from(byte & 15)];
        }
        std::str::from_utf8(&text).is_ok_and(super::blobs::manifest_blob_exists)
    })
}

pub(super) fn note(key: &str, name: &str, run_own: bool) {
    let Some(manifest) = MANIFEST.get() else { return };
    let Some(key) = parse_key(key) else { return };
    let mut entries = manifest.entries.write().unwrap_or_else(|error| error.into_inner());
    let changed = if run_own {
        entries.remove(&key).is_some()
    } else {
        parse_key(name).is_some_and(|name| entries.insert(key, name) != Some(name))
    };
    if changed {
        DIRTY.store(true, Release);
    }
}

pub(super) fn dirty() -> bool {
    DIRTY.load(Acquire)
}

pub(super) fn save() {
    let Some(manifest) = MANIFEST.get() else { return };
    let _writer = WRITING.lock().unwrap_or_else(|error| error.into_inner());
    let mut entries: Vec<_> = {
        let entries = manifest.entries.read().unwrap_or_else(|error| error.into_inner());
        if !DIRTY.swap(false, Relaxed) {
            return;
        }
        entries.iter().map(|(&key, &name)| (key, name)).collect()
    };
    entries.sort_unstable();
    let mut bytes = Vec::with_capacity(HEADER + entries.len() * KEY * 2);
    bytes.extend_from_slice(TAG);
    bytes.extend_from_slice(&manifest.identity);
    for (key, name) in &entries {
        bytes.extend_from_slice(key);
        bytes.extend_from_slice(name);
    }
    if let Err(error) = write_manifest(&manifest.path, &bytes) {
        DIRTY.store(true, Release);
        tracing::warn!(%error, "pipeline warm manifest: save failed");
    } else {
        tracing::info!(entries = entries.len(), skipped = SKIPPED.load(Relaxed), "pipeline warm manifest: saved");
    }
}

fn write_manifest(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_data()
        })
        .and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn decode(bytes: &[u8], identity: &[u8; 32]) -> Option<Entries> {
    let (header, records) = bytes.split_at_checked(HEADER)?;
    if &header[..TAG.len()] != TAG || &header[TAG.len()..] != identity
        || !records.len().is_multiple_of(KEY * 2)
    {
        return None;
    }
    Some(records.chunks_exact(KEY * 2).map(|record| {
        let (key, name) = record.split_at(KEY);
        (key.try_into().unwrap(), name.try_into().unwrap())
    }).collect())
}

fn parse_key(text: &str) -> Option<[u8; KEY]> {
    if text.len() != KEY * 2 {
        return None;
    }
    let mut key = [0; KEY];
    let nibble = |ch| match ch {
        b'0'..=b'9' => Some(ch - b'0'),
        b'a'..=b'f' => Some(ch - b'a' + 10),
        _ => None,
    };
    for (byte, pair) in key.iter_mut().zip(text.as_bytes().chunks_exact(2)) {
        *byte = nibble(pair[0])? << 4 | nibble(pair[1])?;
    }
    Some(key)
}

fn identity(dir: &Path) -> io::Result<[u8; 32]> {
    let mut executable = blake3::Hasher::new();
    executable.update_reader(File::open(std::env::current_exe()?)?)?;
    let mut hash = blake3::Hasher::new();
    feed(&mut hash, TAG);
    feed(&mut hash, executable.finalize().as_bytes());
    feed(&mut hash, dir.as_os_str().as_encoded_bytes());
    feed(&mut hash, crate::shader_cache::build());
    feed(&mut hash, &crate::shader_replace::identity());
    feed(&mut hash, super::samplers::manifest_identity());
    for module in ["d3d12.dll", "D3D12Core.dll"] {
        feed(&mut hash, module.as_bytes());
        if let Some(digest) = module_digest(module)? {
            feed(&mut hash, digest.as_bytes());
        } else {
            feed(&mut hash, &[]);
        }
    }
    let mut vars: Vec<_> = std::env::vars_os().filter_map(|(key, value)| {
        let key = key.into_string().ok()?.to_ascii_uppercase();
        manifest_setting(&key).then_some((key, value))
    }).collect();
    vars.sort_unstable();
    for (key, value) in vars {
        feed(&mut hash, key.as_bytes());
        feed(&mut hash, value.as_encoded_bytes());
    }
    Ok(*hash.finalize().as_bytes())
}

fn manifest_setting(key: &str) -> bool {
    // Capture paths and the choice to consult the index do not change pipeline contents.
    (key.starts_with("LARP_") || key.starts_with("VKD3D_"))
        && !matches!(key, "LARP_WARM_MANIFEST" | "LARP_WARM_MANIFEST_SKIP_RECIPES" | "LARP_CAPTURE"
            | "LARP_PIPELINE_BLOB_INDEX_PARALLEL" | "LARP_D3D12_TRACE_FIRST_LOAD" | "LARP_SHADER_EARLY_WARM"
            | "LARP_NVIDIA_CREATE_READAHEAD")
}

fn feed(hash: &mut blake3::Hasher, bytes: &[u8]) {
    hash.update(&(bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

fn module_digest(name: &str) -> io::Result<Option<blake3::Hash>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the name is terminated. The D3D12 runtime is held by the device.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return Ok(None);
    }
    let mut path = vec![0; 32768];
    // SAFETY: the module is live and the buffer holds the given capacity.
    let size = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    if !(1..path.len()).contains(&size) {
        return Err(io::Error::last_os_error());
    }
    let path = std::ffi::OsString::from_wide(&path[..size]);
    let mut data = blake3::Hasher::new();
    data.update_reader(File::open(path)?)?;
    Ok(Some(data.finalize()))
}
