//! Exports the two data symbols the D3D12 loader reads to pick the Agility
//! SDK's runtime (`src/agility.rs`), and compiles the replacement shaders.
//!
//! The replacement shaders (`shaders/replace/`, its `README.md`) are loaded
//! by the layer from `target/shader-replace/`, compiled. They are compiled
//! here so that no build of the program leaves them out or behind their
//! sources: each `<16 hex>.<stage>.hlsl` into `<16 hex>.<stage>.dxil` when
//! that is missing or older than the source or its includes, and a
//! `.views` or `.interface` file beside a
//! source is copied beside the output. A file that fails, or is misnamed,
//! fails the build.
//!
//! The compiler is dxc: the one `DXC` names, else on a Windows host the
//! newest of the Windows Kits, else `dxc` on the path. Flags: `-O3` (dxc's
//! default, stated); validation on, which also writes the container's hash
//! (native D3D12 refuses a container without one outside developer mode);
//! `-Qstrip_reflect` drops the reflection part, which no runtime reads.
//!
//! The script runs again when anything under `shaders/` changes, and when
//! the output folder does: a compiled file taken out of it (to see a fault
//! go with a replacement) is put back by the next build. A build that
//! wrote into that folder is therefore followed by one more run of the
//! script, which normally skips recompilation.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(larp_pgo_gen)");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKVersion,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKPath,DATA");
        // A `winmm.dll` proxy beside the program is loaded by `mods::load_all`,
        // not while Windows starts the process: mods that read the host's
        // name then see `LARP_HOST_NAME` (`src/host_name.rs`).
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:winmm.dll");
        // Windows reads `D3D12SDKVersion` when `d3d12.dll` is loaded: on
        // its first use, after `agility::choose` set it in `main`.
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:d3d12.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
    replacements();
}

/// A replacement's stage names and dxc's target profiles.
const STAGES: [(&str, &str); 4] = [("compute", "cs_6_6"), ("pixel", "ps_6_6"), ("vertex", "vs_6_6"), ("mesh", "ms_6_6")];

/// The target profile of a file named `<16 hex>.<stage>` (without its
/// extension); `None` for any other name.
fn profile(name: &str) -> Option<&'static str> {
    let (hash, stage) = name.split_once('.')?;
    if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    STAGES.iter().find(|(s, _)| *s == stage).map(|(_, p)| *p)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Every literal local include, even inside conditional branches. Unknown
/// include forms rebuild this shader so the compiler resolves them itself.
fn dependency_time(path: &Path, source: &str, seen: &mut HashSet<PathBuf>) -> Option<SystemTime> {
    let mut newest = modified(path)?;
    for line in source.trim_start_matches('\u{feff}').lines().map(str::trim_start) {
        if line.trim_end().ends_with('\\') || line.contains("??/") {
            return None;
        }
        if line.starts_with("//") {
            continue;
        }
        if line.contains("??=") || line.contains("%:") {
            return None;
        }
        let Some((prefix, directive)) = line.split_once('#') else { continue; };
        let directive = directive.trim_start();
        if !prefix.is_empty() && directive.starts_with("include") {
            return None;
        }
        if !prefix.is_empty() {
            continue;
        }
        if directive.starts_with('/') {
            return None;
        }
        let Some(include) = directive.strip_prefix("include").map(str::trim_start) else { continue; };
        let (file, _) = include.strip_prefix('"')?.split_once('"')?;
        let path = path.parent()?.join(file).canonicalize().ok()?;
        if seen.insert(path.clone()) {
            let contents = std::fs::read_to_string(&path).ok()?;
            newest = newest.max(dependency_time(&path, &contents, seen)?);
        }
    }
    Some(newest)
}

fn dxc() -> PathBuf {
    if let Some(named) = std::env::var_os("DXC").filter(|d| !d.is_empty()) {
        return named.into();
    }
    #[cfg(windows)]
    {
        let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
        let mut found: Vec<PathBuf> = std::fs::read_dir(kits)
            .into_iter()
            .flatten()
            .flatten()
            .map(|version| version.path().join("x64").join("dxc.exe"))
            .filter(|exe| exe.is_file())
            .collect();
        found.sort();
        if let Some(newest) = found.pop() {
            return newest;
        }
    }
    "dxc".into()
}

/// True if the source file requests `-enable-16bit-types` in its leading
/// comment header (`// dxc: ... -enable-16bit-types`). Opting in per file
/// leaves existing 32-bit replacement containers bit-identical.
fn wants_16bit_types(source: &str) -> bool {
    source
        .lines()
        .take(8)
        .filter_map(|l| l.trim().strip_prefix("// dxc:"))
        .any(|opts| opts.split_whitespace().any(|o| o == "-enable-16bit-types"))
}

/// One file compiled; written beside the output and renamed, so a reader
/// never sees half a file, and on failure the old output stays.
fn compile(
    dxc: &Path,
    from: &Path,
    to: &Path,
    profile: &str,
    heap_size: Option<u32>,
    opt_flag: &str,
    use_16bit: bool,
) -> Result<(), String> {
    let part = to.with_extension("dxil.part");
    let mut command = Command::new(dxc);
    command.args(["-nologo", "-T", profile, "-E", "main", "-HV", "2021", opt_flag, "-Qstrip_reflect"]);
    if use_16bit {
        command.arg("-enable-16bit-types");
    }
    if let Some(size) = heap_size {
        command.arg(format!("-DLARP_VIEW_HEAP_SIZE={size}u"));
    }
    let grouped_lighting = to.components().any(|part| part.as_os_str() == "lighting-raw-loads");
    if grouped_lighting {
        command.arg("-DLARP_LIGHTING_GROUP_RAW_LOADS");
    }
    let structured = to.components().any(|part| part.as_os_str() == "structured-cascades");
    if structured && from.parent().and_then(Path::file_name).is_some_and(|name| name == "replace") {
        command.arg("-DLARP_GATHER_CASCADES");
    }
    // Keep newer cross-compilers compatible with the Windows SDK validator.
    command.args(["-validator-version", "1.8"]);
    let run = command
        .arg(from)
        .arg("-Fo")
        .arg(&part)
        .output()
        .map_err(|e| format!("dxc ({}) did not start: {e}; name the compiler in DXC", dxc.display()))?;
    if !run.status.success() {
        return Err(format!("{}:\n{}", from.display(), String::from_utf8_lossy(&run.stderr)));
    }
    std::fs::rename(&part, to).map_err(|e| format!("{}: {e}", to.display()))
}

fn parallel_jobs() -> usize {
    if let Ok(val) = std::env::var("LARP_DXC_JOBS")
        && let Ok(n) = val.trim().parse::<usize>()
    {
        return n.clamp(1, 16);
    }
    std::thread::available_parallelism().map_or(2, |n| n.get().min(4))
}

fn replacements() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let shaders = repo.join("shaders");
    let sources = shaders.join("replace");
    let out = repo.join("target").join("shader-replace");
    println!("cargo:rerun-if-changed={}", shaders.display());
    println!("cargo:rerun-if-changed={}", out.display());
    println!("cargo:rerun-if-env-changed=DXC");
    println!("cargo:rerun-if-env-changed=LARP_DXC_JOBS");
    let entries = std::fs::read_dir(&sources).unwrap_or_else(|e| panic!("{}: {e}", sources.display()));
    let flags = modified(&repo.join("apps/larp/build.rs"));
    let mut bundled = Vec::new();
    let mut files: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
    files.sort();
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    let mut failed: Vec<String> = Vec::new();
    let mut inputs_for_cargo = HashSet::new();
    let mut jobs: Vec<(&Path, PathBuf, &'static str, Option<u32>, &'static str, bool)> = Vec::new();
    for path in &files {
        let (Some(name), Some(kind)) =
            (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|e| e.to_str()))
        else {
            continue;
        };
        if !matches!(kind, "hlsl" | "views" | "interface") {
            continue;
        }
        let Some(profile) = profile(name) else {
            failed.push(format!("{}: not named <16 hex digits>.<compute|pixel|vertex|mesh>.{kind}", path.display()));
            continue;
        };
        let from = modified(path);
        if kind != "hlsl" {
            let to = out.join(format!("{name}.{kind}"));
            bundled.push(to.clone());
            if modified(&to) < from
                && let Err(e) = std::fs::copy(path, &to)
            {
                failed.push(format!("{}: {e}", to.display()));
            }
            continue;
        }
        let source = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut included = HashSet::new();
        let inputs = dependency_time(path, &source, &mut included).zip(flags).map(|(a, b)| a.max(b));
        inputs_for_cargo.extend(included);
        let uses_layout = source.lines().any(|line| line.trim() == "#include \"view_heap_layout.hlsli\"");
        let use_16bit = wants_16bit_types(&source);
        let needs_nvidia_od = name == "191ecaed66eea3b1.compute";
        let grouped_lighting = matches!(name, "2fe078146e7045ff.compute" | "915ed81ea580a276.compute" | "87df99711607dd60.compute");
        let gather = matches!(name, "915ed81ea580a276.compute" | "87df99711607dd60.compute");
        let variants: Vec<(PathBuf, Option<u32>, &str)> = [
            (out.clone(), uses_layout.then_some(1_000_000), "-O3"),
        ]
        .into_iter()
        .chain(uses_layout.then(|| (out.join("heap-2097152"), Some(2_097_152), "-O3")))
        .chain(grouped_lighting.then(|| (out.join("lighting-raw-loads"), Some(1_000_000), "-O3")))
        .chain(grouped_lighting.then(|| (out.join("lighting-raw-loads").join("heap-2097152"), Some(2_097_152), "-O3")))
        .chain(gather.then(|| (out.join("structured-cascades"), Some(1_000_000), "-O3")))
        .chain(gather.then(|| (out.join("structured-cascades").join("heap-2097152"), Some(2_097_152), "-O3")))
        .chain(needs_nvidia_od.then(|| (out.join("nvidia-od"), uses_layout.then_some(1_000_000), "-O2")))
        .chain((needs_nvidia_od && uses_layout).then(|| {
            (out.join("nvidia-od").join("heap-2097152"), Some(2_097_152), "-O2")
        }))
        .collect();
        for (dir, heap_size, opt_flag) in variants {
            std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
            let to = dir.join(format!("{name}.dxil"));
            bundled.push(to.clone());
            if inputs.is_some_and(|last| modified(&to).is_some_and(|made| made >= last)) {
                continue;
            }
            jobs.push((path.as_path(), to, profile, heap_size, opt_flag, use_16bit));
        }
    }
    let structured = shaders.join("structured-cascades").join("191ecaed66eea3b1.compute.hlsl");
    let structured_source = std::fs::read_to_string(&structured)
        .unwrap_or_else(|e| panic!("{}: {e}", structured.display()));
    let mut included = HashSet::new();
    let structured_inputs = dependency_time(&structured, &structured_source, &mut included);
    inputs_for_cargo.extend(included);
    let mut inputs_for_cargo: Vec<_> = inputs_for_cargo.into_iter().collect();
    inputs_for_cargo.sort();
    for path in inputs_for_cargo {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    for (heap_size, subdir) in [(1_000_000, ""), (2_097_152, "heap-2097152")] {
        let dir = out.join("structured-cascades").join(subdir);
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        let to = dir.join("191ecaed66eea3b1.compute.dxil");
        bundled.push(to.clone());
        if !structured_inputs.is_some_and(|last| modified(&to).is_some_and(|made| made >= last)) {
            jobs.push((&structured, to, "cs_6_6", Some(heap_size), "-O2", false));
        }
    }
    if !jobs.is_empty() {
        let compiler = dxc();
        // Keep large compute shaders (e.g. >150 KiB such as 191ecaed66eea3b1)
        // serialized so peak compiler RAM never stacks across parallel workers (#249).
        const HEAVY_SHADER_BYTES: u64 = 150 * 1024;
        let (serial_jobs, parallel_jobs_list): (Vec<_>, Vec<_>) = jobs
            .into_iter()
            .partition(|(from, _, _, _, _, _)| std::fs::metadata(from).is_ok_and(|m| m.len() > HEAVY_SHADER_BYTES));
        for (from, to, profile, heap_size, opt_flag, use_16bit) in serial_jobs {
            if let Err(e) = compile(&compiler, from, &to, profile, heap_size, opt_flag, use_16bit) {
                failed.push(e);
            }
        }
        if !parallel_jobs_list.is_empty() {
            let workers = parallel_jobs().min(parallel_jobs_list.len());
            let next = AtomicUsize::new(0);
            let compile_failed = Mutex::new(Vec::new());
            std::thread::scope(|scope| {
                for _ in 0..workers {
                    scope.spawn(|| {
                        loop {
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            let Some(&(from, ref to, profile, heap_size, opt_flag, use_16bit)) =
                                parallel_jobs_list.get(index)
                            else {
                                break;
                            };
                            if let Err(e) = compile(&compiler, from, to, profile, heap_size, opt_flag, use_16bit) {
                                compile_failed.lock().unwrap().push((index, e));
                            }
                        }
                    });
                }
            });
            let mut compile_failed = compile_failed.into_inner().unwrap();
            compile_failed.sort_by_key(|(index, _)| *index);
            failed.extend(compile_failed.into_iter().map(|(_, e)| e));
        }
    }
    assert!(failed.is_empty(), "replacement shaders:\n{}", failed.join("\n"));

    // Only embed outputs owned by this build, including reused files and heap variants.
    let mut index = String::from("&[\n");
    for path in bundled {
        let key = path.strip_prefix(&out).unwrap().to_str().unwrap().replace('\\', "/");
        index.push_str(&format!("({key:?}, include_bytes!({path:?}) as &[u8]),\n"));
    }
    index.push(']');
    let generated = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("shaders.rs");
    std::fs::write(generated, index).unwrap();
}
