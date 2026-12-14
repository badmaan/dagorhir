//! `larp`: Windows launcher and command-line front end.

#[cfg(not(feature = "diagnostics"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(feature = "diagnostics")]
#[global_allocator]
static GLOBAL: diag_alloc::CountingMiMalloc = diag_alloc::CountingMiMalloc;

mod advisor;
mod agility;
mod census;
mod copyback;
mod effects;
mod heap_events;
mod hooks;
mod host_name;
mod hud_virtual;
mod image_residency;
mod inspect;
mod mips;
mod mods;
#[cfg(windows)]
mod nvprofile;
mod pieces;
mod run;
mod shader;
mod subrender;
mod translate;
mod weather;
mod ziplogs;

static SHADERS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/shaders.rs"));

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "larp",
    version,
    about = "Run an Xbox Series title natively on Windows"
)]
struct Cli {
    /// Display language (e.g. en, de, fr, es, pl, pt-BR, tr, zh-CN, zh-TW, auto).
    #[arg(long, global = true, value_name = "TAG")]
    lang: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Summarise one PE image: headers, sections, imports, TLS, build id.
    Inspect {
        file: PathBuf,
        /// List every imported function.
        #[arg(long)]
        imports: bool,
        /// List every exported function.
        #[arg(long)]
        exports: bool,
    },
    /// Aggregate the imports of every PE image under the given paths and
    /// show which ones our runtime covers. Defaults to the game directory
    /// (`LARP_GAME_DIR`).
    Census {
        paths: Vec<PathBuf>,
        /// Do not count host pass-through as covered.
        #[arg(long)]
        strict: bool,
        /// List every missing `dll!function`, most used first.
        #[arg(long)]
        missing: bool,
    },
    /// List the `dll!export` pairs an import library describes.
    LibExports {
        lib: PathBuf,
        /// List every export, not just per-DLL counts.
        #[arg(long)]
        list: bool,
    },
    /// Find shader containers in files or directories (also inside engine
    /// archives, if uncompressed) and report their layout.
    ShaderInfo {
        paths: Vec<PathBuf>,
        /// Print one line per container found.
        #[arg(long)]
        verbose: bool,
        /// Also list the decoded native instructions (implies --verbose).
        #[arg(long)]
        disasm: bool,
    },
    /// Run every shader found (containers, SGD5 files) through the
    /// translator and report what it cannot handle yet.
    Translate {
        paths: Vec<PathBuf>,
        /// Check emitted DXIL with dxil.dll's validator (`LARP_DXIL`,
        /// else the newest Windows SDK's).
        #[arg(long)]
        validate: bool,
        /// Also create a host D3D12 pipeline for each emitted shader.
        #[arg(long)]
        pipelines: bool,
        /// Print one line per program and outcome.
        #[arg(long)]
        list: bool,
        /// Worker threads (default: every logical core).
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Prepare, map and bind a title executable; with --execute, run it.
    Run {
        exe: PathBuf,
        /// What unimplemented imports do when called.
        #[arg(long, value_enum, default_value_t = Unimplemented::Trap)]
        unimplemented: Unimplemented,
        /// Disable host pass-through (everything must be implemented by us).
        #[arg(long)]
        strict: bool,
        /// Actually start the title. Without it, stop after binding.
        #[arg(long)]
        execute: bool,
        /// The console model the title sees (device type, memory). Without
        /// it, the one chosen in the settings menu, else Series X.
        #[arg(long, value_enum)]
        console: Option<Console>,
        /// The title's budget for streamed memory (texture levels and
        /// geometry) in MB, in place of the one it sets for the console it
        /// sees: for a card with less memory than that console. Lower
        /// only; the title drops levels to fit.
        #[arg(long, value_name = "MB", value_parser = parse_budget_mb)]
        stream_budget: Option<u64>,
        /// The budget of the card's memory the layer goes by, in MB, in
        /// place of the system's where it is lower: for a card other
        /// programs share, or to run as a smaller card.
        #[arg(long, value_name = "MB", value_parser = parse_budget_mb)]
        card_budget: Option<u64>,
        /// Arguments for the title, after `--` (it reads the whole command
        /// line; a title that relaunches itself passes some).
        #[arg(last = true)]
        title_args: Vec<String>,
    },
    /// Show the paths the environment gives (`LARP_GAME_DIR`,
    /// `LARP_CACHE_DIR`, `LARP_DATA_DIR`) and check them.
    Config,
    /// Bundle the latest logs and settings into a `.zip` with the Windows
    /// username stripped out for safe bug reports.
    ZipLogs,
    /// Inspect or set NVIDIA's shader heap (driver setting `0x001ABC0F`) to
    /// 1024 or 2048 MiB to prevent `0x887A0005` Device Lost crashes.
    #[cfg(windows)]
    NvProfile {
        /// Set the shader heap to 1024 or 2048 MiB (requires Administrator).
        #[arg(long, value_name = "MB")]
        mb: Option<u32>,
        /// Remove the "Larp (shader heap)" profile (requires Administrator).
        #[arg(long)]
        remove: bool,
        /// Extra executable names to include alongside `larp.exe`.
        #[arg(long = "exe", value_name = "EXE")]
        exes: Vec<String>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Unimplemented {
    Trap,
    Zero,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Console {
    SeriesX,
    SeriesS,
}

const MAX_BUDGET_MB: u64 = 1_048_576;

fn parse_budget_mb(value: &str) -> Result<u64, String> {
    let mb = value
        .parse::<u64>()
        .map_err(|_| format!("budget must be a positive integer in MB (1..={MAX_BUDGET_MB})"))?;
    if (1..=MAX_BUDGET_MB).contains(&mb) {
        Ok(mb)
    } else {
        Err(format!(
            "budget must be a positive integer in MB (1..={MAX_BUDGET_MB})"
        ))
    }
}

#[cfg(windows)]
fn configured_game(dir: &std::path::Path) -> Option<PathBuf> {
    let manifest = std::fs::read_to_string(dir.join("MicrosoftGame.config")).ok()?;
    let (_, entry) = manifest.split_once("<Executable Name=\"")?;
    let (name, _) = entry.split_once('"')?;
    let file = std::path::Path::new(name);
    if file.file_name()? != file.as_os_str() || !file.extension()?.eq_ignore_ascii_case("exe") {
        return None;
    }
    let path = dir.join(file);
    path.is_file().then_some(path)
}

#[cfg(windows)]
fn launch_options() -> Result<Option<Cli>> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows_sys::{Win32::UI::Controls::Dialogs::*, core::w};

    if std::env::args_os().nth(1).is_some() {
        return Ok(Some(Cli::parse()));
    }
    let launch = |exe: OsString| {
        Cli::parse_from(["larp".into(), "run".into(), exe, "--execute".into()])
    };
    let cfg = larp_core::Config::load()?;
    if let Some(exe) = std::fs::read_to_string(cfg.data_dir.join("last-game.txt"))
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .or_else(|| configured_game(cfg.game_dir.as_deref()?))
        .or_else(|| configured_game(std::env::current_exe().ok()?.parent()?))
    {
        return Ok(Some(launch(exe.into_os_string())));
    }
    let mut path = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrTitle: w!("Dagorhir - Choose your game executable"),
        lpstrFilter: w!("Game executable (*.exe)\0*.exe\0"),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    // SAFETY: the UTF-16 buffer and filters live through this synchronous dialog.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        let error = unsafe { CommDlgExtendedError() };
        anyhow::ensure!(error == 0, "Cannot open the file picker ({error:#x})");
        return Ok(None);
    }
    let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    Ok(Some(launch(OsString::from_wide(&path[..end]))))
}

fn main() -> Result<()> {
    // Hardcode proven shader translator settings before any worker threads
    // spawn so out-of-the-box zero-env-var launches match the warmed cache key
    // without modifying `larp-shader` source bytes.
    // SAFETY: Called strictly single-threaded at the start of `main()`.
    unsafe {
        std::env::set_var("LARP_F16_NATIVE", "1");
        std::env::set_var("LARP_INTERP_HIGH_HALF", "1");
        std::env::set_var("LARP_MESH_EXACT", "1");
        // Program-specific lowerings participate in each shader's cache key.
        for key in ["LARP_SHADER_MESH_SAMPLE_ONCE", "LARP_SHADER_MATRIX_ROWS", "LARP_SHADER_TABLE_BOUNDS",
                    "LARP_SHADER_MESH_RECORDS_WIDE", "LARP_SHADER_MESH_NORM", "LARP_SHADER_MATERIAL_GROUPS",
                    "LARP_SHADER_PIXEL_MASKS", "LARP_SHADER_LEAF_ZERO"] {
            if std::env::var_os(key).is_none() {
                std::env::set_var(key, "1");
            }
        }
    }
    // Configure mimalloc purge/commit options before logging or worker threads
    // spawn so `mi_option_set` runs strictly single-threaded.
    let mimalloc_report = mimalloc_opt::configure();
    #[cfg(feature = "diagnostics")]
    let diag_alloc_count = diag_alloc::configure();
    larp_hle::on_pre_trim(mimalloc_opt::collect_force);
    let agility_degraded = agility::choose();
    let _log = larp_core::logging::init();
    #[cfg(feature = "diagnostics")]
    mimalloc_report.log(Some(diag_alloc_count));
    #[cfg(not(feature = "diagnostics"))]
    mimalloc_report.log(None);
    larp_tracy::thread_name("larp-main");
    larp_tracy::wait_for_profiler();
    #[cfg(windows)]
    let Some(cli) = launch_options()? else { return Ok(()) };
    #[cfg(not(windows))]
    let cli = Cli::parse();

    larp_core::i18n::initialize(cli.lang.as_deref());
    match cli.command {
        Command::Inspect {
            file,
            imports,
            exports,
        } => inspect::run(&file, imports, exports),
        Command::Census {
            paths,
            strict,
            missing,
        } => census::run(paths, strict, missing),
        Command::LibExports { lib, list } => inspect::lib_exports(&lib, list),
        Command::ShaderInfo {
            paths,
            verbose,
            disasm,
        } => shader::run(paths, verbose || disasm, disasm),
        Command::Translate {
            paths,
            validate,
            pipelines,
            list,
            jobs,
        } => {
            // `LARP_VIEW_LIMIT=<null slot>`: translate as on a host whose view heap is capped
            // there, with the end of the title's slots that follows from it.
            if let Some(n) = view_limit_from_env(std::env::var("LARP_VIEW_LIMIT").ok().as_deref()) {
                larp_hle::translate_as_host(n);
            }
            translate::run(paths, validate, pipelines, list, jobs)
        }
        Command::Run {
            exe,
            unimplemented,
            strict,
            execute,
            console,
            stream_budget,
            card_budget,
            title_args,
        } => {
            // First thing on the execute path, before anything that can load a
            // DLL: `menu_choices` below queries NVIDIA's API, and `nvapi64.dll`
            // pulls in a `winmm.dll` proxy beside larp.exe as its own
            // dependency. A proxy or mod reads the process' name once, in its
            // `DllMain`, so `LARP_HOST_NAME` (see `host_name::apply`) has to
            // be in place by then, or a patch gated on that name stays off.
            let host = execute.then(host_name::apply);
            // Windows' own D3D12 runtime costs the device buffer views by byte
            // offset; said once the log is up, since `choose` runs before it.
            agility::warn_if_degraded(agility_degraded);
            // The start options chosen in the settings menu, where the
            // environment and the command line leave them.
            let (stream_budget, card_budget) = run::menu_choices(&exe, stream_budget, card_budget);
            if let Some(host) = host {
                arm_pgo_flush_watcher();
                advisor::check();
                mods::load_all(host);
            }
            run::run(
                &exe,
                unimplemented,
                strict,
                execute,
                console,
                stream_budget,
                card_budget,
                &title_args,
            )
        }
        Command::Config => show_config(),
        Command::ZipLogs => ziplogs::run(),
        #[cfg(windows)]
        Command::NvProfile { mb, remove, exes } => {
            let own = std::env::current_exe()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
            let names = nvprofile::exe_names(own.as_deref(), &exes);
            if remove {
                nvprofile::remove()
            } else if let Some(mb) = mb {
                nvprofile::install(mb, &names)
            } else {
                nvprofile::status(&exes)
            }
        }
    }
}

/// When built for Stage 1 PGO instrumentation (`-C profile-generate=... --cfg larp_pgo_gen`)
/// and launched with `LARP_PGO_FLUSH_TRIGGER=<path>`, watches for `<path>` to appear,
/// flushes LLVM's `.profraw` counters via `__llvm_profile_write_file()`, and writes
/// `<path>.done`. Needed because `larp` ends via `TerminateProcess`, which bypasses
/// CRT `atexit` PGO flushing.
#[cfg(larp_pgo_gen)]
fn arm_pgo_flush_watcher() {
    unsafe extern "C" {
        fn __llvm_profile_write_file() -> i32;
    }
    let Ok(trigger) = std::env::var("LARP_PGO_FLUSH_TRIGGER") else {
        return;
    };
    let trigger = trigger.trim().to_owned();
    if trigger.is_empty() {
        return;
    }
    let trigger_path = std::path::PathBuf::from(trigger);
    let done_path = std::path::PathBuf::from(format!("{}.done", trigger_path.display()));
    let _ = std::thread::Builder::new()
        .name("larp-pgo-flush".into())
        .spawn(move || {
            loop {
                if std::fs::remove_file(&trigger_path).is_ok() {
                    // SAFETY: Linked from LLVM's `clang_rt.profile` runtime when
                    // compiled with `-C profile-generate=... --cfg larp_pgo_gen`.
                    let rc = unsafe { __llvm_profile_write_file() };
                    let _ = std::fs::write(&done_path, format!("rc={rc}\n"));
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
}

#[cfg(not(larp_pgo_gen))]
#[inline(always)]
fn arm_pgo_flush_watcher() {}

#[cfg(test)]
mod tests {
    use super::{parse_budget_mb, Cli};
    use clap::Parser;

    #[test]
    fn budget_parser_accepts_positive_values_without_shift_overflow() {
        assert_eq!(parse_budget_mb("1").unwrap(), 1);
        assert_eq!(parse_budget_mb("1048576").unwrap(), 1_048_576);
        assert!(parse_budget_mb("0").is_err());
        assert!(parse_budget_mb("1048577").is_err());
        assert!(parse_budget_mb("18446744073709551615").is_err());
    }

    #[test]
    fn run_budgets_reject_zero_and_values_above_one_tib() {
        for option in ["--stream-budget", "--card-budget"] {
            for value in ["0", "1048577"] {
                let parsed = Cli::try_parse_from(["larp", "run", "game.exe", option, value]);
                assert!(parsed.is_err(), "{option} {value} should be rejected");
            }
        }
        assert!(Cli::try_parse_from([
            "larp",
            "run",
            "game.exe",
            "--stream-budget",
            "1048576",
            "--card-budget",
            "1"
        ])
        .is_ok());
    }
}

fn show_config() -> Result<()> {
    let cfg = larp_core::Config::load()?;
    let game = match &cfg.game_dir {
        Some(p) if p.exists() => format!("{}", p.display()),
        Some(p) => format!("{}  (does not exist)", p.display()),
        None => "(not set)".to_owned(),
    };
    let tag = larp_core::i18n::language();
    let lang_name = larp_core::i18n::language_name(tag).unwrap_or(tag);
    println!("language    : {tag} ({lang_name})");
    println!("game_dir    : {game}");
    println!("cache_dir   : {}", cfg.cache_dir.display());
    println!("data_dir    : {}", cfg.data_dir.display());
    for p in cfg.game_dir.iter().chain([&cfg.cache_dir, &cfg.data_dir]) {
        if let Err(e) = larp_core::ensure_outside_repo(p) {
            println!("POLICY VIOLATION: {e}");
        }
    }
    Ok(())
}

/// Paths given on the command line, or the game directory (`LARP_GAME_DIR`).
pub(crate) fn default_paths(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    if !paths.is_empty() {
        return Ok(paths);
    }
    let game = larp_core::Config::load()?.game_dir;
    anyhow::ensure!(game.is_some(), "no paths given and LARP_GAME_DIR is not set");
    Ok(game.into_iter().collect())
}

/// Parses the diagnostic null-slot override. Trim shell-added whitespace, as other LARP switches do.
fn view_limit_from_env(value: Option<&str>) -> Option<u32> {
    value.and_then(|value| value.trim().parse().ok())
}

#[cfg(test)]
mod view_limit_tests {
    use super::view_limit_from_env;

    #[test]
    fn view_limit_accepts_shell_whitespace() {
        assert_eq!(view_limit_from_env(Some(" 1024 ")), Some(1024));
        assert_eq!(view_limit_from_env(Some("1024 ")), Some(1024));
        assert_eq!(view_limit_from_env(Some("\t1024\n")), Some(1024));
    }

    #[test]
    fn view_limit_ignores_missing_or_invalid_values() {
        for value in [None, Some(""), Some("   "), Some("abc"), Some("4294967296")] {
            assert_eq!(view_limit_from_env(value), None, "{value:?}");
        }
    }
}

/// Startup `mimalloc` option tuning (safe Windows defaults).
///
/// Controlled by:
/// - `LARP_MIMALLOC_LOW01_OPT`: default ON (`1`); set `0`/`false`/`off`/`no`
///   to leave mimalloc's built-in defaults untouched.
/// - `LARP_MIMALLOC_PURGE_DELAY`: purge delay in milliseconds (`-1` disables
///   purging, `0..=600_000` ms clamped; default `2000` ms).
///
/// Keeps `arena_eager_commit = 2` (OS-aware lazy commit on Windows, avoiding
/// Probe #28 Private RAM blowup) and leaves `purge_decommits` at mimalloc's
/// default ON so freed pages decommit cleanly.
mod mimalloc_opt {
    use std::ffi::{c_int, c_long};

    // Option indices from `libmimalloc-sys` 0.1.49 (`c_src/mimalloc/{v2,v3}/include/mimalloc.h`).
    // Verified directly against `typedef enum mi_option_e`:
    //   3 = mi_option_deprecated_eager_commit
    //   4 = mi_option_arena_eager_commit
    //   5 = mi_option_purge_decommits
    //  14 = mi_option_deprecated_eager_commit_delay
    //  15 = mi_option_purge_delay
    //  24 = mi_option_arena_purge_mult
    // (Previous indices 7/8/9/15/16 accidentally wrote `mi_option_purge_delay = 1 ms`!)
    const MI_OPTION_EAGER_COMMIT: c_int = 3;
    const MI_OPTION_ARENA_EAGER_COMMIT: c_int = 4;
    const MI_OPTION_PURGE_DECOMMITS: c_int = 5;
    const MI_OPTION_EAGER_COMMIT_DELAY: c_int = 14;
    const MI_OPTION_PURGE_DELAY: c_int = 15;
    const MI_OPTION_ARENA_PURGE_MULT: c_int = 24;

    pub(crate) const DEFAULT_PURGE_DELAY_MS: i32 = 30_000;
    pub(crate) const DEFAULT_ARENA_PURGE_MULT: i32 = 1;
    pub(crate) const DEFAULT_ARENA_EAGER_COMMIT: i32 = 2;
    pub(crate) const DEFAULT_EAGER_COMMIT_DELAY: i32 = 1;

    unsafe extern "C" {
        fn mi_version() -> c_int;
        fn mi_option_get(option: c_int) -> c_long;
        fn mi_option_set(option: c_int, value: c_long);
        fn mi_collect(force: bool);
    }

    pub(crate) fn collect_force() {
        // SAFETY: `mi_collect(true)` is thread-safe and returns freed pages
        // to the OS right before `LARP_TRIM_AFTER_PREWARM` trims working set.
        unsafe { mi_collect(true) };
    }

    #[derive(Debug, Clone, Copy)]
    pub(crate) struct MimallocReport {
        version: c_int,
        enabled: bool,
        prev_purge_delay_ms: i64,
        purge_delay_ms: i64,
        arena_purge_mult: i64,
        purge_decommits: i64,
        eager_commit: i64,
        arena_eager_commit: i64,
        eager_commit_delay: i64,
    }

    impl MimallocReport {
        pub(crate) fn log(&self, diag_alloc_count: Option<bool>) {
            let allocator = match diag_alloc_count {
                Some(true) => "mimalloc+copystat",
                Some(false) => "mimalloc(copystat-off)",
                None => "mimalloc",
            };
            tracing::info!(
                allocator,
                mimalloc_version = self.version,
                opt_enabled = self.enabled,
                prev_purge_delay_ms = self.prev_purge_delay_ms,
                purge_delay_ms = self.purge_delay_ms,
                arena_purge_mult = self.arena_purge_mult,
                purge_decommits = self.purge_decommits,
                eager_commit = self.eager_commit,
                arena_eager_commit = self.arena_eager_commit,
                eager_commit_delay = self.eager_commit_delay,
                "mimalloc low01 tuning"
            );
        }
    }


    pub(crate) fn configure() -> MimallocReport {
        let enabled = true;
        let purge_delay_ms = DEFAULT_PURGE_DELAY_MS;
        // SAFETY: Called once at the very start of `main()` before spawning
        // any threads, matching mimalloc's single-threaded `mi_option_set`
        // requirement.
        unsafe {
            let version = mi_version();
            let prev_purge_delay_ms = i64::from(mi_option_get(MI_OPTION_PURGE_DELAY));
            if enabled {
                mi_option_set(MI_OPTION_PURGE_DELAY, c_long::from(purge_delay_ms));
                if purge_delay_ms >= 0 {
                    mi_option_set(MI_OPTION_ARENA_PURGE_MULT, c_long::from(DEFAULT_ARENA_PURGE_MULT));
                }
                mi_option_set(MI_OPTION_EAGER_COMMIT, 1);
                mi_option_set(MI_OPTION_ARENA_EAGER_COMMIT, c_long::from(DEFAULT_ARENA_EAGER_COMMIT));
                mi_option_set(MI_OPTION_EAGER_COMMIT_DELAY, c_long::from(DEFAULT_EAGER_COMMIT_DELAY));
            }
            MimallocReport {
                version,
                enabled,
                prev_purge_delay_ms,
                purge_delay_ms: i64::from(mi_option_get(MI_OPTION_PURGE_DELAY)),
                arena_purge_mult: i64::from(mi_option_get(MI_OPTION_ARENA_PURGE_MULT)),
                purge_decommits: i64::from(mi_option_get(MI_OPTION_PURGE_DECOMMITS)),
                eager_commit: i64::from(mi_option_get(MI_OPTION_EAGER_COMMIT)),
                arena_eager_commit: i64::from(mi_option_get(MI_OPTION_ARENA_EAGER_COMMIT)),
                eager_commit_delay: i64::from(mi_option_get(MI_OPTION_EAGER_COMMIT_DELAY)),
            }
        }
    }
}

/// Diagnostics global allocator wrapper that keeps `mimalloc::MiMalloc` as the
/// backing heap while forwarding live-block accounting to `larp_gpu::copystat`.
#[cfg(feature = "diagnostics")]
mod diag_alloc {
    use std::alloc::{GlobalAlloc, Layout};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    static COUNTING_ENABLED: AtomicBool = AtomicBool::new(true);

    pub(crate) fn configure() -> bool {
        let enabled = !matches!(
            std::env::var("LARP_DIAG_ALLOC_COUNT")
                .ok()
                .map(|v| v.trim().to_ascii_lowercase())
                .as_deref(),
            Some("0" | "false" | "off" | "no")
        );
        COUNTING_ENABLED.store(enabled, Relaxed);
        enabled
    }

    pub(crate) struct CountingMiMalloc;

    // SAFETY: Every allocation delegates directly to `mimalloc::MiMalloc`
    // unchanged; accounting only updates relaxed atomics and never allocates.
    unsafe impl GlobalAlloc for CountingMiMalloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: caller's contract forwarded to `MiMalloc`.
            let at = unsafe { mimalloc::MiMalloc.alloc(layout) };
            if !at.is_null() && COUNTING_ENABLED.load(Relaxed) {
                larp_hle::alloc_stats::record_alloc(at, layout.size());
            }
            at
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            // SAFETY: caller's contract forwarded to `MiMalloc`.
            let at = unsafe { mimalloc::MiMalloc.alloc_zeroed(layout) };
            if !at.is_null() && COUNTING_ENABLED.load(Relaxed) {
                larp_hle::alloc_stats::record_alloc(at, layout.size());
            }
            at
        }

        unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
            if COUNTING_ENABLED.load(Relaxed) {
                larp_hle::alloc_stats::record_dealloc(at, layout.size());
            }
            // SAFETY: caller's contract forwarded to `MiMalloc`.
            unsafe { mimalloc::MiMalloc.dealloc(at, layout) };
        }

        unsafe fn realloc(&self, at: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            // SAFETY: caller's contract forwarded to `MiMalloc`.
            let moved = unsafe { mimalloc::MiMalloc.realloc(at, layout, new_size) };
            if !moved.is_null() && COUNTING_ENABLED.load(Relaxed) {
                larp_hle::alloc_stats::record_realloc(at, layout.size(), moved, new_size);
            }
            moved
        }
    }
}
