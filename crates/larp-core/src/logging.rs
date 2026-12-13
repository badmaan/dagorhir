//! One tracing setup for every binary.
//!
//! Filter with `LARP_LOG` (falls back to `RUST_LOG`), e.g.
//! `LARP_LOG=larp_loader=trace,info`. A plain release build logs info
//! and above whatever the filter asks for; a build with the `diagnostics`
//! feature can log every level and by default logs the layer's own debug
//! lines too.
//!
//! # Levels
//!
//! - `error`: something failed and has consequences the layer cannot
//!   cover (the device is removed, a call with no fallback fails).
//! - `warn`: something went wrong or is not supported and the layer fell
//!   back in a way that may show (a feature refused, a file missing, a view
//!   left null). Once per kind, with a count if it repeats; never for an
//!   expected event.
//! - `info`, what a release build shows: what is running (build, console,
//!   title, device, the settings and switches in effect, the upscaler),
//!   milestones (the world is running, the title exited), and the periodic
//!   frame line with the presents' timing. A few dozen lines at the start,
//!   then a few lines each report.
//! - `debug`, what a diagnostics build shows: the periodic reports of
//!   counters, once-per-kind notes, the debugging switches' states, and
//!   events that come at most a few hundred times a run.
//! - `trace`: one line per object, call or frame beyond that; shown only
//!   when `LARP_LOG` asks for it.
//!
//! # Form
//!
//! - A message starts with its subject and a colon (`copy queue: ...`,
//!   `pipelines: ...`): the thing it is about, in plain words, not the
//!   module, which the target already names.
//! - Then what happened, in plain words. A report says what it counts and
//!   over what (`per frame`, `since the last line`).
//! - Every number has a label and a unit (`sent 12.3 MB/frame`,
//!   `waited 0.4 ms`); identifiers are fields (`hash=...`).
//! - No history and no commentary: no "as before", run names, or why the
//!   code is as it is. That is for comments.
//! - A count that shows a wrong premise when it is not 0 says `expected 0`.
//! - A long report continues on lines indented two spaces; no line much
//!   past 200 characters.

use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, SyncSender};
use std::thread::JoinHandle;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// The most verbose level this build can log.
const CAP: LevelFilter = if cfg!(feature = "diagnostics") {
    LevelFilter::TRACE
} else {
    LevelFilter::INFO
};

/// The filter without `LARP_LOG`: info, and in a diagnostics build the
/// debug lines of the layer's own crates (every target starting `larp`).
const DEFAULT: &str = if cfg!(feature = "diagnostics") {
    "info,larp=debug"
} else {
    "info"
};

/// Keeps the optional background log writer alive and drains it on exit.
pub struct LogGuard {
    queue: Option<SyncSender<Vec<u8>>>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for LogGuard {
    fn drop(&mut self) {
        if let Some(queue) = self.queue.take() {
            let _ = queue.send(Vec::new());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

static DROPPED: AtomicU64 = AtomicU64::new(0);

struct LogWriter(Option<SyncSender<Vec<u8>>>);

enum EventWriter<'a> {
    Queued(&'a SyncSender<Vec<u8>>),
    Stderr(io::Stderr),
}

impl Write for EventWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Self::Queued(queue) => {
                if !bytes.is_empty() && queue.try_send(bytes.to_vec()).is_err() {
                    DROPPED.fetch_add(1, Relaxed);
                }
                Ok(bytes.len())
            }
            Self::Stderr(stderr) => stderr.write(bytes),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Queued(_) => Ok(()),
            Self::Stderr(stderr) => stderr.flush(),
        }
    }
}

impl<'a> MakeWriter<'a> for LogWriter {
    type Writer = EventWriter<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        EventWriter::Stderr(io::stderr())
    }

    fn make_writer_for(&'a self, metadata: &tracing::Metadata<'_>) -> Self::Writer {
        // Errors and warnings still go directly to stderr, including those
        // logged immediately before an abnormal exit.
        if *metadata.level() >= tracing::Level::INFO && let Some(queue) = &self.0 {
            EventWriter::Queued(queue)
        } else {
            self.make_writer()
        }
    }
}

fn background_writer() -> LogGuard {
    let mut guard = LogGuard { queue: None, worker: None };
    if std::env::var_os("LARP_ASYNC_LOG").is_some_and(|v| v == "1") {
        let (queue, receive) = mpsc::sync_channel::<Vec<u8>>(512);
        if let Ok(worker) = std::thread::Builder::new().name("larp-log".into()).spawn(move || {
            let mut stderr = io::stderr();
            while let Ok(bytes) = receive.recv() {
                if bytes.is_empty() {
                    break;
                }
                let _ = stderr.write_all(&bytes);
                let dropped = DROPPED.swap(0, Relaxed);
                if dropped != 0 {
                    let _ = writeln!(stderr, "logging: discarded {dropped} messages while the log writer was busy");
                }
            }
        }) {
            guard.queue = Some(queue);
            guard.worker = Some(worker);
        }
    }
    guard
}

pub fn init() -> LogGuard {
    let filter = std::env::var("LARP_LOG")
        .or_else(|_| std::env::var("RUST_LOG"))
        .ok()
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| EnvFilter::new(DEFAULT));
    let guard = background_writer();
    let _ = tracing_subscriber::registry()
        .with(CAP)
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(true)
                .with_writer(LogWriter(guard.queue.clone())),
        )
        .try_init();
    guard
}
