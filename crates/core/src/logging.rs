//! Minimal redacted failure logging (Task 30a).
//!
//! The module has two parts:
//!
//! - a pure event renderer that turns an [`Event`] into one JSON object, and
//! - a stderr JSONL writer that ignores its own failures so a broken sink can
//!   never fail an indexed operation.
//!
//! Events carry a fixed operation, event, and phase; opaque process-local path
//! refs and op ids; a typed error kind; counts; and a duration. They never
//! carry content, query text, filter values, absolute paths, home paths, or a
//! raw `Display`/`Debug` of an IO or SQLite error. File, retention, and support
//! bundles are out of scope for 30a.

use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Schema version of one JSONL line.
pub const SCHEMA: u32 = 1;

/// Typed failure kind. The message behind the error is never retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// OS I/O failure.
    Io,
    /// SQLite/database failure.
    Db,
    /// Corrupt or unreadable database content.
    Corrupt,
    /// Database is busy (`SQLITE_BUSY`).
    Busy,
    /// Database is locked (`SQLITE_LOCKED`).
    Locked,
    /// Invalid input or an unsupported/rejected query.
    Invalid,
    /// Feature or operation is not implemented.
    NotImplemented,
    /// Anything not classified above.
    Other,
}

impl ErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::Io => "io",
            ErrorKind::Db => "db",
            ErrorKind::Corrupt => "corrupt",
            ErrorKind::Busy => "busy",
            ErrorKind::Locked => "locked",
            ErrorKind::Invalid => "invalid",
            ErrorKind::NotImplemented => "not_implemented",
            ErrorKind::Other => "other",
        }
    }

    /// Classify an OS error without keeping its message.
    pub fn from_io(err: &io::Error) -> Self {
        match err.kind() {
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => ErrorKind::Busy,
            io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => ErrorKind::Invalid,
            io::ErrorKind::NotFound
            | io::ErrorKind::PermissionDenied
            | io::ErrorKind::AlreadyExists => ErrorKind::Io,
            _ => ErrorKind::Io,
        }
    }

    /// Classify a SQLite error without keeping its message.
    pub fn from_rusqlite(err: &rusqlite::Error) -> Self {
        match err {
            rusqlite::Error::InvalidParameterName(_) | rusqlite::Error::InvalidQuery => {
                ErrorKind::Invalid
            }
            rusqlite::Error::Utf8Error(..) => ErrorKind::Corrupt,
            rusqlite::Error::InvalidColumnType { .. }
            | rusqlite::Error::InvalidColumnName { .. } => ErrorKind::Corrupt,
            rusqlite::Error::SqliteFailure(_, _) => match err.sqlite_error_code() {
                Some(rusqlite::ffi::ErrorCode::DatabaseBusy) => ErrorKind::Busy,
                Some(rusqlite::ffi::ErrorCode::DatabaseLocked) => ErrorKind::Locked,
                Some(rusqlite::ffi::ErrorCode::DatabaseCorrupt) => ErrorKind::Corrupt,
                _ => ErrorKind::Db,
            },
            _ => ErrorKind::Db,
        }
    }

    /// Classify a generic user-facing string without storing the string.
    ///
    /// Organizer and IPC failures are `String` messages at the current API.
    /// Only known messages are mapped; everything else is `Other`.
    pub fn from_text(text: &str) -> Self {
        match text {
            "could not open the index" | "could not prepare the app data folder" => {
                ErrorKind::Corrupt
            }
            "could not scan folder" | "file is no longer available" => ErrorKind::Io,
            "indexing failed"
            | "search failed"
            | "could not load settings"
            | "could not save settings" => ErrorKind::Db,
            "invalid search query"
            | "search query is too long"
            | "invalid kind filter"
            | "file is not indexed"
            | "opening executable files is not allowed"
            | "enter a valid folder path"
            | "folder path must be absolute"
            | "folder does not exist"
            | "folder path is not a folder"
            | "invalid theme" => ErrorKind::Invalid,
            "organizer state is unavailable" | "worker failed" => ErrorKind::Other,
            _ => ErrorKind::Other,
        }
    }
}

/// Optional counts carried by a failure event.
#[derive(Debug, Clone, Copy, Default)]
pub struct Counts {
    pub entries: Option<usize>,
    pub upserts: Option<usize>,
    pub removals: Option<usize>,
    pub unchanged: Option<usize>,
    pub resumed_from: Option<usize>,
}

/// A redacted, serializable diagnostic event.
#[derive(Debug, Clone)]
pub struct Event {
    pub schema: u32,
    pub op: &'static str,
    pub event: &'static str,
    pub phase: &'static str,
    pub root_ref: Option<String>,
    pub path_ref: Option<String>,
    pub error: Option<ErrorKind>,
    pub counts: Option<Counts>,
    pub duration_ms: u64,
    pub op_id: String,
}

impl Event {
    #[allow(clippy::too_many_arguments)]
    fn new(
        op: &'static str,
        event: &'static str,
        phase: &'static str,
        root: Option<&Path>,
        path: Option<&Path>,
        error: Option<ErrorKind>,
        counts: Option<Counts>,
        duration_ms: u64,
    ) -> Self {
        Self {
            schema: SCHEMA,
            op,
            event,
            phase,
            root_ref: root.map(path_ref),
            path_ref: path.map(path_ref),
            error,
            counts,
            duration_ms,
            op_id: next_op_id(),
        }
    }
}

/// Build a failure event.
pub fn failure(
    op: &'static str,
    phase: &'static str,
    error: ErrorKind,
    root: Option<&Path>,
    path: Option<&Path>,
    counts: Option<Counts>,
    duration_ms: u64,
) -> Event {
    Event::new(
        op,
        "failed",
        phase,
        root,
        path,
        Some(error),
        counts,
        duration_ms,
    )
}

/// Build a non-failure guard event (for example a metadata-only content purge).
pub fn guard(
    op: &'static str,
    phase: &'static str,
    root: Option<&Path>,
    path: Option<&Path>,
    duration_ms: u64,
) -> Event {
    Event::new(op, "guard", phase, root, path, None, None, duration_ms)
}

fn next_op_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    format!("{nanos:x}-{counter:08x}")
}

fn process_salt() -> u64 {
    static SALT: OnceLock<u64> = OnceLock::new();
    *SALT.get_or_init(|| {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0);
        let address = &SALT as *const OnceLock<u64> as u64;
        nanos ^ address.rotate_left(29) ^ (u64::from(std::process::id()) << 32)
    })
}

fn fnv1a(bytes: &[u8], seed: u64) -> u64 {
    let mut hash = seed ^ 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// A stable-in-process, non-reversible ref for a path.
///
/// The per-process salt keeps the ref useful for correlation inside one run
/// without allowing offline reversal of known paths.
pub fn path_ref(path: &Path) -> String {
    let value = path.to_string_lossy();
    format!("{:016x}", fnv1a(value.as_bytes(), process_salt()))
}

fn json_counts(counts: &Counts) -> String {
    format!(
        "{{\"entries\":{},\"upserts\":{},\"removals\":{},\"unchanged\":{},\"resumed_from\":{}}}",
        counts
            .entries
            .map(|v| v.to_string())
            .unwrap_or_else(|| "null".into()),
        counts
            .upserts
            .map(|v| v.to_string())
            .unwrap_or_else(|| "null".into()),
        counts
            .removals
            .map(|v| v.to_string())
            .unwrap_or_else(|| "null".into()),
        counts
            .unchanged
            .map(|v| v.to_string())
            .unwrap_or_else(|| "null".into()),
        counts
            .resumed_from
            .map(|v| v.to_string())
            .unwrap_or_else(|| "null".into()),
    )
}

fn optional_ref(value: &Option<String>) -> String {
    value
        .as_deref()
        .map(|ref_| format!("\"{ref_}\""))
        .unwrap_or_else(|| "null".into())
}

/// Render one event as a single-line JSON object.
///
/// Pure and deterministic for a given event. All string fields are fixed
/// operation/phase names or hex refs, so no JSON escaping is required.
pub fn render_event(event: &Event) -> String {
    let error = event
        .error
        .map(|kind| format!("\"{}\"", kind.as_str()))
        .unwrap_or_else(|| "null".into());
    format!(
        r#"{{"schema":{},"op":"{}","event":"{}","phase":"{}","root_ref":{},"path_ref":{},"error":{},"counts":{},"duration_ms":{},"op_id":"{}"}}"#,
        event.schema,
        event.op,
        event.event,
        event.phase,
        optional_ref(&event.root_ref),
        optional_ref(&event.path_ref),
        error,
        event
            .counts
            .as_ref()
            .map(json_counts)
            .unwrap_or_else(|| "null".into()),
        event.duration_ms,
        event.op_id
    )
}

/// A JSONL writer over any sink. Write errors are ignored by design.
pub struct Jsonl<W: Write> {
    inner: W,
}

impl<W: Write> Jsonl<W> {
    pub fn new(inner: W) -> Self {
        Self { inner }
    }

    /// Write one event line. Sink failures are swallowed.
    pub fn write_event(&mut self, event: &Event) {
        let _ = writeln!(self.inner, "{}", render_event(event));
    }
}

/// Capture sink for tests. It is a no-op unless installed by a test.
static CAPTURE: Mutex<Option<Box<dyn Write + Send>>> = Mutex::new(None);

/// Install a capture sink for a test. Tests must clear it afterwards.
pub fn set_capture_sink(sink: Box<dyn Write + Send>) {
    if let Ok(mut guard) = CAPTURE.lock() {
        *guard = Some(sink);
    }
}

/// Remove the capture sink.
pub fn clear_capture_sink() {
    if let Ok(mut guard) = CAPTURE.lock() {
        *guard = None;
    }
}

/// Emit one event to stderr, or to an installed test capture sink.
///
/// Sink and stderr write failures are ignored: logging must never fail the
/// operation being reported.
pub fn emit(event: &Event) {
    let line = render_event(event);
    if let Ok(mut guard) = CAPTURE.lock() {
        if let Some(sink) = guard.as_mut() {
            let _ = writeln!(sink, "{line}");
            return;
        }
    }
    let mut stderr = io::stderr();
    let _ = writeln!(stderr, "{line}");
}
