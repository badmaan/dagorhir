//! Translated shaders kept on disk (decision 0003): under the configured
//! cache folder, keyed by the container's content, by the translator
//! that translated it (the BLAKE3 of its sources and settings, [`build`]),
//! and by the rules by hash that apply to the container's program
//! (`larp_shader::emit::rules_for`), so a changed translator never serves
//! an old translation, one that did not change keeps its translations
//! through a rebuild, and a rule by hash edited, added or removed translates
//! again only the programs it applies to. Entries go through
//! `larp-pipeline`'s content-addressed cache, which writes them
//! atomically; an entry that does not read back is translated again.
//!
//! The entry stores [`HostShader`] and native metadata. A field added to either
//! must be added to `encode` and `decode` too (entries of older builds
//! are ignored anyway).

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::pipeline::Translated;
use larp_pipeline::{Cache, CacheKey};
use larp_shader::emit::{self, HostShader, StaticSampler, UserData};
use larp_shader::resource::RootIndexedView;
use larp_shader::{Container, HwStage, ResourceType, RootType};

static CACHE: OnceLock<Cache> = OnceLock::new();
static HITS: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);

/// Keeps translated shaders in `dir` from now on.
pub fn use_shader_cache(dir: PathBuf) {
    match Cache::open(dir) {
        Ok(cache) => {
            let _ = CACHE.set(cache);
        }
        Err(e) => tracing::warn!(error = %e, "shader cache: cannot be opened, every shader is translated afresh"),
    }
}

/// Shaders found in the cache and translated since the start.
pub(crate) fn counts() -> (u64, u64) {
    (HITS.load(Ordering::Relaxed), MISSES.load(Ordering::Relaxed))
}

/// What identifies this translator: the BLAKE3 of its sources
/// (`larp_shader::sources`: the rules by hash are not among them, each
/// program's key takes its own, [`cached`]), of this file (the entries' encoding), of
/// the package version, and of the translation settings it runs with (the loop limit, the view heap's null slot and the
/// end of the title's slots there, the clean-up passes, and every
/// `LARP_` switch a translation reads, `larp_shader::SWITCHES`).
pub(crate) fn build() -> &'static [u8; 32] {
    static BUILD: OnceLock<[u8; 32]> = OnceLock::new();
    BUILD.get_or_init(|| {
        crate::descriptor::host::probe_view_limit();
        profile_build()
    })
}

fn profile_build() -> [u8; 32] {
    let limit = larp_shader::emit::loop_limit();
    if limit != larp_shader::emit::DEFAULT_LOOP_LIMIT {
        tracing::info!(
            limit,
            "LARP_SHADER_LOOP_LIMIT: translated loops stop sooner"
        );
    }
    let mut hash = blake3::Hasher::new();
    for source in larp_shader::sources().iter().copied().chain([include_str!("shader_cache.rs")]) {
        hash.update(&(source.len() as u64).to_le_bytes());
        hash.update(source.as_bytes());
    }
    hash.update(env!("CARGO_PKG_VERSION").as_bytes());
    hash.update(&limit.to_le_bytes());
    // So are the view heap's null slot (it differs by host GPU) and the
    // null slot that ends the title's slots there (it follows from the
    // host's own regions, `descriptor/host.rs`): a translation cached
    // with another clamp must not be served.
    hash.update(&larp_shader::emit::view_heap_limit().to_le_bytes());
    hash.update(&larp_shader::emit::view_title_limit().to_le_bytes());
    // And whether the host runs waves of 32 (wave64 programs are made
    // for them then): known once the host is made, as it is now.
    hash.update(&[u8::from(larp_shader::emit::host_uses_wave32())]);
    // And whether the host is NVIDIA's, whose graphics stages read user
    // data at rows the driver cannot know (`larp_shader::emit::USER_ZERO`).
    hash.update(&[u8::from(larp_shader::emit::host_nvidia())]);
    // So are the switches a translation reads: without them here a
    // run with a translator switch set is served the translations an
    // earlier run of the same executable cached with the switch unset.
    for name in larp_shader::SWITCHES {
        hash.update(name.as_bytes());
        hash.update(b"=");
        if let Some(value) = std::env::var_os(name) {
            hash.update(value.as_encoded_bytes());
        }
        hash.update(&[0]);
    }
    // And which clean-up passes ran over the translated code.
    hash.update(&larp_shader::emit::shader_opt().to_le_bytes());
    *hash.finalize().as_bytes()
}

/// Translation and console-side metadata are a single, checksummed entry.
/// A miss returns its translation directly. Never drop a pipeline because
/// its cache entry cannot be read, repaired or published.
pub(crate) fn host_shader(container: &[u8], quad_masked: bool) -> Result<Translated, String> {
    let c = Container::parse(container).map_err(|e| e.to_string())?;
    match CACHE.get() {
        Some(cache) => cached(cache, build(), &c, container, quad_masked),
        None => translate(&c, quad_masked).map(|(t, _)| t).map_err(|e| e.to_string()),
    }
}

type CodeKey = (usize, u64);

fn translate(c: &Container<'_>, quad_masked: bool) -> Result<(Translated, CodeKey), larp_shader::ShaderError> {
    use larp_shader::{FourCC, ShaderError};
    let dxil = c.part(FourCC::DXIL).ok_or(ShaderError::Malformed("no DXIL part"))?;
    let programs = larp_shader::native_programs(dxil.data)?;
    let native = programs
        .iter()
        .find(|p| matches!(p.stage, HwStage::Vs | HwStage::Ps | HwStage::Cs | HwStage::Ms))
        .ok_or(ShaderError::Unsupported {
            offset: 0,
            what: "a container without a vertex, pixel, compute or mesh program",
        })?;
    let code = (native.code.len(), emit::code_key(&native.code));
    let host = emit::translate_native(c, native, quad_masked)?;
    Ok((native_half(host, programs), code))
}

/// Container-only rules keep switch variants separate. The exact original
/// digest, including the GFX10 rules, is rechecked inside the entry using
/// the code key recorded on the miss. Hits need no native unpack or decode.
fn key(build: &[u8; 32], c: &Container<'_>, container: &[u8], quad_masked: bool) -> CacheKey {
    let id = if quad_masked { "shader-quad-mask.dxil" } else { "shader.dxil" };
    let flags = [u8::from(emit::host_uses_wave32()), u8::from(emit::differs_by_diagnostics(container))];
    CacheKey::from_parts(id, 5, &[build, &flags, &emit::rules_for_with_code(c, None), container])
}

const MAX_ENTRY: usize = 16 << 20;

fn cached(
    cache: &Cache,
    build: &[u8; 32],
    c: &Container<'_>,
    container: &[u8],
    quad_masked: bool,
) -> Result<Translated, String> {
    let key = key(build, c, container, quad_masked);
    let path = cache.path_for(&key);
    let entry = {
        let _zone = larp_tracy::zone!("shader cache: read");
        read_limited(&path, MAX_ENTRY).and_then(|bytes| decode(&key, c, &bytes))
    };
    if let Some(t) = entry {
        HITS.fetch_add(1, Ordering::Relaxed);
        tracing::trace!(path = %path.display(), "shader cache: from the cache");
        return Ok(t);
    }
    let (t, code) = translate(c, quad_masked).map_err(|e| e.to_string())?;
    MISSES.fetch_add(1, Ordering::Relaxed);
    if let Err(e) = publish(cache, &key, c, code, &t) {
        static WARNED: AtomicBool = AtomicBool::new(false);
        if !WARNED.swap(true, Ordering::Relaxed) {
            tracing::warn!(error = %e, "shader cache: could not save translation, using it in memory");
        }
    }
    Ok(t)
}

pub(crate) fn read_limited(path: &std::path::Path, cap: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let size = usize::try_from(file.metadata().ok()?.len()).ok()?;
    if size > cap {
        return None;
    }
    let mut bytes = Vec::with_capacity(size + 1);
    file.take((size + 1) as u64).read_to_end(&mut bytes).ok()?;
    if bytes.len() != size {
        return None;
    }
    Some(bytes)
}

fn publish(cache: &Cache, key: &CacheKey, c: &Container<'_>, code: CodeKey, t: &Translated) -> anyhow::Result<()> {
    let _zone = larp_tracy::zone!("shader cache: encode");
    anyhow::ensure!(t.host.dxil.len() <= MAX_ENTRY, "oversize DXIL");
    let bytes = encode(key, c, code, t);
    anyhow::ensure!(bytes.len() <= MAX_ENTRY, "oversize shader cache entry");
    // Synchronous atomic publication avoids a writer queue or
    // pending writes to drain on shutdown.
    cache.store(key, &bytes)
}

/// [`Translated`] of `host` and the console programs of its container.
pub(crate) fn native_half(host: larp_shader::emit::HostShader, programs: Vec<larp_shader::NativeProgram>) -> Translated {
    use larp_shader::HwStage;
    let [stores, stores_by_address, stores_images] = if programs.is_empty() {
        [true; 3]
    } else {
        let mut stores = [false; 3];
        for program in &programs {
            for (seen, found) in stores.iter_mut().zip(classify_stores(program)) {
                *seen |= found;
            }
            if stores == [true; 3] {
                break;
            }
        }
        stores
    };
    let threads = programs.iter().find_map(|p| match p.io {
        larp_shader::native::StageIo::Cs(cs) => Some(cs.threads),
        _ => None,
    });
    let depth_first = depth_first(&programs);
    let used = programs
        .into_iter()
        .find(|p| {
            matches!(
                p.stage,
                HwStage::Vs | HwStage::Ps | HwStage::Ms | HwStage::Cs
            )
        })
        .map(|p| p.used)
        .unwrap_or_default();
    Translated {
        host, used, stores, stores_by_address, stores_images, threads, depth_first, replaced: false, bind_plan: OnceLock::new(),
    }
}

/// Classify writes to buffers, raw addresses, and textures in one decode.
fn classify_stores(program: &larp_shader::NativeProgram) -> [bool; 3] {
    use larp_shader::gfx10::{Encoding, decode};
    let Ok(code) = decode(&program.code) else {
        return [true; 3];
    };
    let mut result = [false; 3];
    let writes = |name: Option<&str>| name.is_none_or(|n| n.contains("store") || n.contains("atomic"));
    let writes_buffer = |name: Option<&str>| writes(name) && !name.is_some_and(|n| n.contains("scratch"));
    for i in &code {
        match i.encoding {
            Encoding::Mubuf | Encoding::Mtbuf => {
                result[0] |= writes_buffer(i.name());
            }
            Encoding::Smem | Encoding::Flat | Encoding::Global => {
                let writes = writes_buffer(i.name());
                result[0] |= writes;
                result[1] |= writes;
            }
            Encoding::Sop1 => {
                let unknown = i.name().is_none_or(|n| matches!(n, "s_setpc_b64" | "s_swappc_b64"));
                result[0] |= unknown;
                result[1] |= unknown;
            }
            Encoding::Mimg => result[2] |= writes(i.name()),
            _ => {}
        }
        if result == [true; 3] {
            break;
        }
    }
    result
}

/// Whether the console depth-tests the pixel program before it
/// runs (its depth control's test-before-the-program bit, 12, with no depth,
/// stencil or coverage export, bits 0 to 2 and 8). For the diagnostics'
/// counts: the translation declares such a program early depth and stencil
/// to the host unless its outputs' kinds forbid it (`larp_shader`
/// `lower::early_depth`), and its quad mask variant does not.
fn depth_first(programs: &[larp_shader::NativeProgram]) -> bool {
    use larp_shader::native::StageIo;
    programs.iter().any(|p| {
        matches!((p.stage, &p.io), (HwStage::Ps, StageIo::Ps { db_shader_control, .. })
            if db_shader_control & 1 << 12 != 0 && db_shader_control & (0b111 | 1 << 8) == 0)
    })
}

/// Overlap native translation with D3D12CreateDevice. This is deliberately
/// speculative. The workers never enter host(), publish a live Shader or
/// touch the catalog's readiness counters. The normal path selects entries
/// using the measured hardware profile even if adapter selection changes.
pub(crate) fn warm_during_device_create(vendor: u32) -> Option<std::sync::Arc<AtomicBool>> {
    if vendor != 0x10de
        || cfg!(feature = "diagnostics")
        || emit::sites::counted()
        || std::env::var_os("LARP_SHADER_EARLY_WARM").is_none_or(|v| v != "1")
        || std::env::var_os("LARP_SKIP_STARTUP_WAIT").is_some_and(|v| v == "1")
        || crate::host::on_wine()
    {
        return None;
    }
    let cache = CACHE.get()?;
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let cancel = stop.clone();
    std::thread::Builder::new().name("larp-early-shaders".into()).spawn(move || {
        let started = std::time::Instant::now();
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let workers = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 8));
        let profile = crate::descriptor::host::portable_nvidia_profile();
        let build = profile.run(profile_build);
        let next = std::sync::atomic::AtomicUsize::new(0);
        let written = AtomicU64::new(0);
        let found = AtomicU64::new(0);
        let failed = AtomicU64::new(0);
        crate::pipeline::warm_containers(|items| {
            std::thread::scope(|scope| {
                for _ in 0..workers {
                    let worker = || profile.run(|| {
                        while !cancel.load(Ordering::Relaxed) {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(&bytes) = items.get(i) else { break };
                            let Ok(c) = Container::parse(bytes) else { continue };
                            let key = key(&build, &c, bytes, false);
                            // Only the normal consumer serves cache hits. It checks
                            // integrity and repairs corrupt entries as usual.
                            if cache.path_for(&key).is_file() {
                                found.fetch_add(1, Ordering::Relaxed);
                                continue;
                            }
                            if cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            let Ok((t, code)) = translate(&c, false) else {
                                failed.fetch_add(1, Ordering::Relaxed);
                                continue;
                            };
                            if let Err(e) = publish(cache, &key, &c, code, &t) {
                                tracing::warn!(error = %e, "early shaders: publication failed");
                                cancel.store(true, Ordering::Relaxed);
                                break;
                            }
                            written.fetch_add(1, Ordering::Relaxed);
                        }
                    });
                    if std::thread::Builder::new()
                        .name("larp-early-translate".into())
                        .stack_size(8 << 20)
                        .spawn_scoped(scope, worker)
                        .is_err()
                    {
                        break;
                    }
                }
            });
        });
        tracing::info!(
            workers,
            written = written.load(Ordering::Relaxed),
            present = found.load(Ordering::Relaxed),
            failed = failed.load(Ordering::Relaxed),
            ms = started.elapsed().as_millis() as u64,
            "early shaders: device creation overlap"
        );
    }).ok()?;
    Some(stop)
}

const MAGIC: &[u8; 4] = b"SVM1";
const STAGES: [HwStage; 8] = [
    HwStage::Ls,
    HwStage::Hs,
    HwStage::Es,
    HwStage::Gs,
    HwStage::Vs,
    HwStage::Ps,
    HwStage::Ms,
    HwStage::Cs,
];

fn write_root(out: &mut Vec<u8>, r: RootType) {
    let tag: u32 = match r {
        RootType::Constants => 0,
        RootType::Descriptor => 1,
        RootType::Table => 2,
        RootType::ImmediateSampler => 3,
        RootType::ResourceHeap => 4,
        RootType::SamplerHeap => 5,
        RootType::Other(_) => 6,
    };
    out.extend(tag.to_le_bytes());
    if let RootType::Other(x) = r {
        out.extend(x.to_le_bytes());
    }
}

/// Little-endian words and length-prefixed lists.
fn encode(key: &CacheKey, c: &Container<'_>, code: CodeKey, t: &Translated) -> Vec<u8> {
    let s = &t.host;
    let mut out = Vec::with_capacity(s.dxil.len() + 256 + 23 * t.used.len());
    let word = |out: &mut Vec<u8>, v: u32| out.extend(v.to_le_bytes());
    out.extend(MAGIC);
    out.extend((code.0 as u64).to_le_bytes());
    out.extend(code.1.to_le_bytes());
    out.extend(emit::rules_for_with_code(c, Some(code)));
    out.push(u8::from(t.stores)
        | (u8::from(t.stores_by_address) << 1)
        | (u8::from(t.stores_images) << 2)
        | (u8::from(t.depth_first) << 3)
        | (u8::from(t.threads.is_some()) << 4));
    if let Some(threads) = t.threads {
        for n in threads {
            word(&mut out, n);
        }
    }
    word(&mut out, t.used.len() as u32);
    for u in &t.used {
        let kind = match u.kind {
            ResourceType::Srv => 0,
            ResourceType::Sampler => 1,
            ResourceType::Cbv => 2,
            ResourceType::Uav => 3,
            ResourceType::Other(x) => 4 + u32::from(x),
        };
        word(&mut out, kind);
        write_root(&mut out, u.root);
        for v in [u.table_offset_dwords, u.lower_bound, u.stride] {
            word(&mut out, v);
        }
        out.extend([u.dwords, u.user_data, u.slot]);
    }

    let stage = STAGES.iter().position(|&x| x == s.stage).expect("hardware stage") as u32;
    word(&mut out, stage);
    word(&mut out, s.dxil.len() as u32);
    out.extend(&s.dxil);
    word(&mut out, s.user_data.len() as u32);
    for u in &s.user_data {
        word(&mut out, u.index);
        word(&mut out, u.slot.into());
        write_root(&mut out, u.root);
        word(&mut out, u.dword);
    }
    word(&mut out, s.samplers.len() as u32);
    for sampler in &s.samplers {
        for &v in sampler {
            word(&mut out, v);
        }
    }
    word(&mut out, s.static_samplers.len() as u32);
    for t in &s.static_samplers {
        let [u, v, w] = t.address;
        let words = [
            t.filter,
            u,
            v,
            w,
            t.mip_lod_bias.to_bits(),
            t.max_anisotropy,
            t.comparison,
            t.border,
            t.min_lod.to_bits(),
            t.max_lod.to_bits(),
        ];
        for v in words {
            word(&mut out, v);
        }
    }
    for slots in [&s.root_cbvs, &s.root_srvs, &s.root_uavs] {
        word(&mut out, slots.len() as u32);
        out.extend(slots);
    }
    word(&mut out, s.root_indexed_views.len() as u32);
    for view in &s.root_indexed_views {
        for value in [
            u32::from(view.table_slot),
            u32::from(view.constant_slot),
            view.constant_dword,
            view.byte_offset,
            u32::from(view.shift),
        ] {
            word(&mut out, value);
        }
    }
    word(&mut out, s.half_views.len() as u32);
    for &(slot, dword) in &s.half_views {
        word(&mut out, u32::from(slot));
        word(&mut out, dword);
    }
    word(&mut out, s.half_accesses);
    for n in s.lds_meetings {
        word(&mut out, n);
    }
    word(&mut out, s.constant_reads.len() as u32);
    for &(slot, dword, end, computed) in &s.constant_reads {
        for value in [u32::from(slot), dword, end, computed] {
            word(&mut out, value);
        }
    }
    word(&mut out, s.slot_views.len() as u32);
    for &(slot, entry) in &s.slot_views {
        word(&mut out, u32::from(slot));
        word(&mut out, entry);
    }
    let checksum = blake3::keyed_hash(key.as_bytes(), &out);
    out.extend(checksum.as_bytes());
    out
}

fn decode(key: &CacheKey, c: &Container<'_>, bytes: &[u8]) -> Option<Translated> {
    struct Reader<'a>(&'a [u8]);
    impl<'a> Reader<'a> {
        fn take(&mut self, n: usize) -> Option<&'a [u8]> {
            let (head, rest) = self.0.split_at_checked(n)?;
            self.0 = rest;
            Some(head)
        }
        fn word(&mut self) -> Option<u32> {
            Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
        }
        fn root(&mut self) -> Option<RootType> {
            Some(match self.word()? {
                0 => RootType::Constants,
                1 => RootType::Descriptor,
                2 => RootType::Table,
                3 => RootType::ImmediateSampler,
                4 => RootType::ResourceHeap,
                5 => RootType::SamplerHeap,
                6 => RootType::Other(self.word()?),
                _ => return None,
            })
        }
        fn list(&mut self) -> Option<Vec<u8>> {
            let n = self.word()? as usize;
            Some(self.take(n)?.to_vec())
        }
    }
    let (bytes, checksum) = bytes.split_at_checked(bytes.len().checked_sub(32)?)?;
    if blake3::keyed_hash(key.as_bytes(), bytes).as_bytes() != checksum {
        return None;
    }
    let mut r = Reader(bytes);
    if r.take(4)? != MAGIC {
        return None;
    }
    let len = usize::try_from(u64::from_le_bytes(r.take(8)?.try_into().ok()?)).ok()?;
    let fnv = u64::from_le_bytes(r.take(8)?.try_into().ok()?);
    if r.take(32)? != emit::rules_for_with_code(c, Some((len, fnv))) {
        return None;
    }
    let flags = r.take(1)?[0];
    if flags & !31 != 0 {
        return None;
    }
    let threads = if flags & 16 != 0 { Some([r.word()?, r.word()?, r.word()?]) } else { None };
    let n = r.word()? as usize;
    let mut used = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        let kind = match r.word()? {
            0 => ResourceType::Srv,
            1 => ResourceType::Sampler,
            2 => ResourceType::Cbv,
            3 => ResourceType::Uav,
            x => ResourceType::Other(u8::try_from(x - 4).ok()?),
        };
        used.push(larp_shader::UsedResource {
            kind,
            root: r.root()?,
            table_offset_dwords: r.word()?,
            lower_bound: r.word()?,
            stride: r.word()?,
            dwords: r.take(1)?[0],
            user_data: r.take(1)?[0],
            slot: r.take(1)?[0],
        });
    }

    let stage = *STAGES.get(r.word()? as usize)?;
    let dxil = r.list()?;
    let n = r.word()? as usize;
    let mut user_data = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        user_data.push(UserData {
            index: r.word()?,
            slot: u8::try_from(r.word()?).ok()?,
            root: r.root()?,
            dword: r.word()?,
        });
    }
    let n = r.word()? as usize;
    let mut samplers = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        samplers.push([r.word()?, r.word()?, r.word()?, r.word()?]);
    }
    let n = r.word()? as usize;
    let mut static_samplers = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        static_samplers.push(StaticSampler {
            filter: r.word()?,
            address: [r.word()?, r.word()?, r.word()?],
            mip_lod_bias: f32::from_bits(r.word()?),
            max_anisotropy: r.word()?,
            comparison: r.word()?,
            border: r.word()?,
            min_lod: f32::from_bits(r.word()?),
            max_lod: f32::from_bits(r.word()?),
        });
    }
    let root_cbvs = r.list()?;
    let root_srvs = r.list()?;
    let root_uavs = r.list()?;
    let n = r.word()? as usize;
    let mut root_indexed_views = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        root_indexed_views.push(RootIndexedView {
            table_slot: u8::try_from(r.word()?).ok()?,
            constant_slot: u8::try_from(r.word()?).ok()?,
            constant_dword: r.word()?,
            byte_offset: r.word()?,
            shift: u8::try_from(r.word()?).ok().filter(|&s| s < 32)?,
        });
    }
    let n = r.word()? as usize;
    let mut half_views = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        half_views.push((u8::try_from(r.word()?).ok()?, r.word()?));
    }
    let half_accesses = r.word()?;
    let lds_meetings = [r.word()?, r.word()?];
    let n = r.word()? as usize;
    let mut constant_reads = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        constant_reads.push((u8::try_from(r.word()?).ok()?, r.word()?, r.word()?, r.word()?));
    }
    let n = r.word()? as usize;
    let mut slot_views = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        slot_views.push((u8::try_from(r.word()?).ok()?, r.word()?));
    }
    let host = HostShader {
        stage,
        dxil,
        user_data,
        samplers,
        static_samplers,
        root_cbvs,
        root_srvs,
        root_uavs,
        root_indexed_views,
        half_views,
        half_accesses,
        lds_meetings,
        constant_reads,
        slot_views,
    };
    r.0.is_empty().then_some(Translated {
        host,
        used,
        stores: flags & 1 != 0,
        stores_by_address: flags & 2 != 0,
        stores_images: flags & 4 != 0,
        depth_first: flags & 8 != 0,
        threads,
        replaced: false,
        bind_plan: OnceLock::new(),
    })
}

#[cfg(test)]
#[path = "../../larp-shader/tests/page_boundaries/dispatch.rs"]
mod page_boundary;

#[cfg(test)]
#[test]
#[ignore = "requires D3D12 with shader model 6.6"]
fn page_boundary_shader_cache_replays_dispatch() {
    use larp_shader::emit::host::Host;

    let host = Host::new().expect("D3D12 host");
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("larp-shader-boundary-{}-{unique}", std::process::id()));
    let cache = Cache::open(&dir).expect("create empty shader cache");
    let lookup = |cache: &Cache, container: &[u8]| {
        let c = Container::parse(container).expect("test container");
        cached(cache, build(), &c, container, false).expect("load shader translation").host
    };

    let before = counts();
    page_boundary::resident_boundary_load(&host, |container| {
        lookup(&cache, container)
    });
    assert_eq!(counts(), (before.0, before.1 + 1), "cold dispatch must translate");

    let cache = Cache::open(&dir).expect("reopen populated shader cache");
    page_boundary::resident_boundary_load(&host, |container| {
        lookup(&cache, container)
    });
    assert_eq!(counts(), (before.0 + 1, before.1 + 1), "warm dispatch must load from disk");
    std::fs::remove_dir_all(dir).expect("remove test shader cache");
}

#[cfg(test)]
#[test]
fn shader_metadata_is_tied_to_the_key_and_checked_before_use() {
    let mut bytes = [0u8; 32];
    bytes[..4].copy_from_slice(b"DXBC");
    bytes[24] = 32;
    let c = Container::parse(&bytes).unwrap();
    let normal = key(&[1; 32], &c, &bytes, false);
    let quad = key(&[1; 32], &c, &bytes, true);
    let other_build = key(&[2; 32], &c, &bytes, false);
    let host = HostShader {
        stage: HwStage::Cs,
        dxil: vec![0, 1, 2, 3],
        user_data: vec![UserData { index: 1, slot: 7, root: RootType::Other(u32::MAX), dword: 3 }],
        samplers: vec![],
        static_samplers: vec![],
        root_cbvs: vec![],
        root_srvs: vec![],
        root_uavs: vec![],
        root_indexed_views: vec![],
        half_views: vec![],
        half_accesses: 3,
        lds_meetings: [1, 2],
        constant_reads: vec![],
        slot_views: vec![],
    };
    let mut t = native_half(host, vec![]);
    t.threads = Some([32, 4, 2]);
    t.stores_images = false;
    t.used.push(larp_shader::UsedResource {
        kind: ResourceType::Other(u8::MAX),
        root: RootType::Table,
        table_offset_dwords: 4,
        lower_bound: 7,
        stride: 16,
        dwords: 8,
        user_data: 3,
        slot: 12,
    });
    let mut entry = encode(&normal, &c, (0, 0), &t);
    let restored = decode(&normal, &c, &entry).unwrap();
    assert_eq!(restored.host, t.host);
    assert_eq!(restored.used, t.used);
    assert_eq!(restored.threads, t.threads);
    assert!(restored.stores && restored.stores_by_address && !restored.stores_images);
    assert!(!restored.replaced && restored.bind_plan.get().is_none());
    assert!(decode(&quad, &c, &entry).is_none());
    assert!(decode(&other_build, &c, &entry).is_none());
    for end in 0..entry.len() {
        assert!(decode(&normal, &c, &entry[..end]).is_none());
    }
    entry[52] ^= 1;
    assert!(decode(&normal, &c, &entry).is_none());
}
