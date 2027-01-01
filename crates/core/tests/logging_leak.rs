//! Logging redaction and capture tests (Task 30a).
//!
//! Fixtures carry unique content/query/home/absolute-path markers. Every
//! captured failure event must contain the schema/required fields and must not
//! contain any marker, absolute path, or raw error text.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use navigate_core::logging::{self, ErrorKind, Jsonl};
use navigate_core::query::{parse_query, Query, QueryPart};
use navigate_core::scan::{scan_options, ScanOptions};
use navigate_core::store::{open, FileRecord};
use tempfile::TempDir;

fn marker() -> String {
    static COUNT: OnceLock<u64> = OnceLock::new();
    let counter = *COUNT.get_or_init(|| 1);
    format!("UNIQUE-30a-{}-{}", std::process::id(), counter)
}

struct ArcSink(Arc<Mutex<Vec<u8>>>);

impl Write for ArcSink {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("sink lock").extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct FailingSink;

impl Write for FailingSink {
    fn write(&mut self, _data: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("sink write failed"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

static CAPTURE_LOCK: Mutex<()> = Mutex::new(());

fn capture_logs<F: FnOnce()>(f: F) -> String {
    let _guard = CAPTURE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let sink = Arc::new(Mutex::new(Vec::new()));
    logging::set_capture_sink(Box::new(ArcSink(sink.clone())));
    f();
    logging::clear_capture_sink();
    let bytes = sink.lock().expect("sink bytes").clone();
    String::from_utf8(bytes).expect("utf8 logs")
}

fn record(path: &str, content: Option<&str>) -> FileRecord {
    FileRecord {
        path: path.to_string(),
        name: Path::new(path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        ext: Some("txt".to_string()),
        size_bytes: content.map(str::len).unwrap_or(0) as u64,
        mtime_ns: 100,
        kind: "text".to_string(),
        content_indexed: content.is_some(),
        extract_version: 1,
        status: "indexed".to_string(),
        content: content.map(str::to_string),
    }
}

#[test]
fn render_event_has_required_fields_and_hashes_paths() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join(format!("UNIQUE-HOME-MARKER-{}", marker()));
    let path = root.join("UNIQUE-FILE-MARKER.txt");
    fs::create_dir_all(&root).expect("create root");

    let event = logging::failure(
        "scan",
        "scan_options",
        ErrorKind::Io,
        Some(&root),
        Some(&path),
        None,
        7,
    );
    let line = logging::render_event(&event);

    for required in [
        r#""schema":1"#,
        r#""op":"scan""#,
        r#""event":"failed""#,
        r#""phase":"scan_options""#,
        r#""error":"io""#,
        r#""root_ref":"#,
        r#""path_ref":"#,
        r#""duration_ms":7"#,
        r#""op_id":"#,
    ] {
        assert!(line.contains(required), "missing {required}: {line}");
    }
    assert_absent(&line, &root.to_string_lossy());
    assert_absent(&line, &path.to_string_lossy());
    assert_absent(&line, "UNIQUE-HOME-MARKER");
    assert_absent(&line, "UNIQUE-FILE-MARKER");

    let root_ref = logging::path_ref(&root);
    assert_eq!(root_ref, logging::path_ref(&root));
    assert_eq!(root_ref.len(), 16);
    assert!(root_ref.chars().all(|ch| ch.is_ascii_hexdigit()));
    assert_ne!(root_ref, logging::path_ref(&path));
}

#[test]
fn error_mapping_drops_io_and_sqlite_messages() {
    let io_error =
        io::Error::other("UNIQUE-IO-MARKER /home/UNIQUE-USER/secret/file.txt permission denied");
    assert_eq!(ErrorKind::from_io(&io_error), ErrorKind::Io);

    let sqlite_error = rusqlite::Error::InvalidParameterName("UNIQUE-SQLITE-MARKER".to_string());
    assert_eq!(ErrorKind::from_rusqlite(&sqlite_error), ErrorKind::Invalid);

    let event = logging::failure(
        "store",
        "upsert",
        ErrorKind::from_io(&io_error),
        None,
        Some(Path::new("/home/UNIQUE-USER/secret/file.txt")),
        None,
        0,
    );
    let line = logging::render_event(&event);
    assert_absent(&line, "UNIQUE-IO-MARKER");
    assert_absent(&line, "UNIQUE-SQLITE-MARKER");
    assert_absent(&line, "/home/UNIQUE-USER");
    assert_absent(&line, "permission denied");
    assert_eq!(
        line.matches(r#""path_ref":"#).count(),
        1,
        "only the hashed ref may be present: {line}"
    );
}

#[test]
fn guard_event_has_no_content_or_query() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir
        .path()
        .join(format!("UNIQUE-GUARD-MARKER-{}.txt", marker()));
    let event = logging::guard("store", "content_guard", None, Some(&path), 0);
    let line = logging::render_event(&event);
    assert!(line.contains(r#""event":"guard""#), "{line}");
    assert!(line.contains(r#""phase":"content_guard""#), "{line}");
    assert!(line.contains(r#""error":null"#), "{line}");
    assert_absent(&line, "UNIQUE-GUARD-MARKER");
}

#[test]
fn failure_events_are_single_line_json_without_markers() {
    let unique = marker();
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join(format!("UNIQUE-HOME-MARKER-{unique}"));
    fs::create_dir_all(&root).expect("create root");
    let content_marker = format!("UNIQUE-CONTENT-MARKER-{unique}");
    let query_marker = format!("UNIQUE-QUERY-MARKER-{unique}");
    let missing_root = root.join("missing");

    let logs = capture_logs(|| {
        // Scan failure with an absolute path containing the home marker.
        let _ = scan_options(&ScanOptions::new(missing_root.clone(), 5, 100));

        // Search failure with a backslash-bearing query containing the query marker.
        let store = open(&dir.path().join("index.db")).expect("open store");
        store
            .upsert_file(&record(
                &format!("{}/a.txt", root.display()),
                Some(&content_marker),
            ))
            .expect("seed content");
        let query = Query {
            parts: vec![QueryPart::Term(format!("{query_marker}\""))],
        };
        let _ = navigate_core::search::search(&query, &store);
    });

    assert!(!logs.is_empty(), "expected failure events");
    for line in logs.lines() {
        assert!(
            line.starts_with('{') && line.ends_with('}'),
            "not one JSON object: {line}"
        );
        for required in [
            r#""schema":1"#,
            "\"op\":",
            "\"event\":",
            "\"phase\":",
            "\"root_ref\":",
            "\"path_ref\":",
            "\"error\":",
            "\"counts\":",
            "\"duration_ms\":",
            "\"op_id\":",
        ] {
            assert!(line.contains(required), "missing {required} in {line}");
        }
        assert_absent(line, &unique);
        assert_absent(line, &content_marker);
        assert_absent(line, &query_marker);
        assert_absent(line, &root.to_string_lossy());
        assert_absent(line, &missing_root.to_string_lossy());
    }
    assert!(logs.contains(r#""op":"scan"#), "logs: {logs}");
    assert!(logs.contains(r#""op":"search"#), "logs: {logs}");
}

#[test]
fn logger_failure_does_not_change_the_operation_result() {
    let dir = TempDir::new().expect("temp dir");
    let missing = dir.path().join("does-not-exist");

    let _guard = CAPTURE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    logging::set_capture_sink(Box::new(FailingSink));
    let error = scan_options(&ScanOptions::new(missing.clone(), 5, 100))
        .expect_err("scan must still return its original error");
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert!(parse_query("still works").is_ok());

    // The JSONL writer's write_event also swallows sink failures.
    let event = logging::failure(
        "store",
        "upsert",
        ErrorKind::Db,
        None,
        Some(Path::new("/data/a.txt")),
        None,
        0,
    );
    let mut writer = Jsonl::new(FailingSink);
    writer.write_event(&event);

    logging::clear_capture_sink();
}

#[test]
fn path_ref_is_not_reversible_from_the_log() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("UNIQUE-SECRET-MARKER.txt");
    let line = logging::render_event(&logging::failure(
        "store",
        "upsert",
        ErrorKind::Db,
        None,
        Some(&path),
        None,
        0,
    ));
    assert_absent(&line, &path.to_string_lossy());
    assert_absent(&line, "UNIQUE-SECRET-MARKER");
    let ref_value = line
        .split(r#""path_ref":""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("path ref");
    assert_eq!(ref_value.len(), 16);
}

fn assert_absent(haystack: &str, needle: &str) {
    assert!(
        !haystack.contains(needle),
        "marker {needle:?} leaked: {haystack}"
    );
}
